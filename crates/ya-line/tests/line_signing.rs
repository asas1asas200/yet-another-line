//! The LINE step's certificate and signatures against implementations independent of ya-line's
//! (ADR 0008): `osslsigncode` and `openssl`, the tools the step ran before ya-line
//! signed by itself, and the `authenticode` crate.
//!
//! - Every 64-bit library of the pinned Runtime, signed by the step's own code, passes
//!   `osslsigncode verify` against ya-line's certificate, with a PE checksum it finds right, and
//!   the `authenticode` crate reads its signature and computes the digest the signature holds.
//! - A library signed by ya-line and by `osslsigncode`, with the same certificate, differs only
//!   where two signatures must: the signing time, the RSA signature, and the checksum over them.
//! - A certificate and signatures an older ya-line made with the tools are kept: the certificate is
//!   used as it is, and the libraries `osslsigncode` signed are taken as signed.
//! - ya-line's certificate is laid out as `openssl req -x509` made it, and `openssl` reads it.
//!
//! Needs `osslsigncode` and `openssl`, which the check container has, and the pinned Runtime's
//! archive in the test-asset directory (`scripts/fetch-test-assets` puts it there).

use crate::common;

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use cms::content_info::ContentInfo;
use cms::signed_data::SignedData;
use common::stand_in::{assets, target_dir};
use der::asn1::{Any, OctetString, SetOfVec, UtcTime};
use der::{Decode, DecodePem, Encode};
use sha2::{Digest, Sha256};
use x509_cert::Certificate;
use ya_line::line_signing::{ensure_cert, runtime_signed, sign_runtime, windows_dlls};
use ya_line::runtime::manifest::{BUILT_IN, Entry, Manifest};

/// The subject the certificate has, as `openssl -subj` takes it.
const SUBJECT: &str = "/C=US/O=Microsoft Corporation/CN=Microsoft Windows";
/// Libraries of the Runtime the comparisons with `osslsigncode` sign: the one the step checks, a
/// small one and a large one.
const COMPARED: [&str; 3] = ["crypt32.dll", "version.dll", "user32.dll"];

/// The pinned Runtime's entry in the built-in manifest.
fn pinned() -> Entry {
    let manifest = Manifest::parse(BUILT_IN).expect("the built-in manifest");
    manifest.recommended().clone()
}

/// Unpacks the pinned Runtime's 64-bit Windows libraries, the ones the LINE step signs, into
/// `dir`, and gives the Runtime's `wine` there, from which the step finds them; `wine` itself is
/// not unpacked.
fn unpack_libraries(dir: &Path) -> PathBuf {
    let pin = pinned();
    let archive = assets().join(pin.url.rsplit('/').next().expect("a file name"));
    assert!(
        archive.is_file(),
        "{} is missing: run scripts/fetch-test-assets",
        archive.display()
    );
    fs::create_dir_all(dir).unwrap();
    let status = Command::new("tar")
        .arg("-xJf")
        .arg(&archive)
        .arg("-C")
        .arg(dir)
        .arg("--wildcards")
        .arg(format!("{}/lib/wine/x86_64-windows/*.dll", pin.root))
        .status()
        .expect("tar runs");
    assert!(status.success(), "the Runtime's libraries did not unpack");
    dir.join(&pin.root).join("bin/wine")
}

/// A Runtime of `names` only, copied from the libraries of `from`, the `wine` of another; gives
/// its `wine`.
fn runtime_of(dir: &Path, from: &Path, names: &[&str]) -> PathBuf {
    let wine = dir.join("bin/wine");
    let dlls = windows_dlls(&wine).unwrap();
    fs::create_dir_all(&dlls).unwrap();
    for name in names {
        fs::copy(windows_dlls(from).unwrap().join(name), dlls.join(name)).unwrap();
    }
    wine
}

/// The `wine` of a Runtime of the libraries [`COMPARED`] alone, the pinned one's, not signed: kept
/// in Cargo's target directory once they are unpacked, as nearly all of the archive is read for
/// them, which takes a processor ten seconds.
fn compared_libraries() -> PathBuf {
    let store = target_dir().join("line-signing");
    let kept = store.join(&pinned().sha256);
    if !kept.is_dir() {
        fs::create_dir_all(&store).unwrap();
        let unpacking = tempfile::tempdir_in(&store).unwrap();
        let all = unpack_libraries(&unpacking.path().join("all"));
        let compared = unpacking.path().join("compared");
        runtime_of(&compared, &all, &COMPARED);
        // Whole from the first; another run may have put its own there meanwhile.
        let put = fs::rename(&compared, &kept);
        assert!(kept.is_dir(), "{put:?}");
    }
    kept.join("bin/wine")
}

/// Runs a tool of the check container, which must succeed, and gives what it printed.
fn run(program: &str, args: &[&dyn AsRef<std::ffi::OsStr>]) -> String {
    let output = Command::new(program)
        .args(args)
        .output()
        .unwrap_or_else(|e| panic!("{program} runs (the check container has it): {e}"));
    let text = String::from_utf8_lossy(&output.stdout).into_owned()
        + &String::from_utf8_lossy(&output.stderr);
    assert!(
        output.status.success(),
        "{program} {args:?} failed:\n{text}",
        args = args
            .iter()
            .map(|a| a.as_ref().to_string_lossy().into_owned())
            .collect::<Vec<_>>()
    );
    text
}

/// What `osslsigncode verify` says of `dll` against the certificate in `pem`, which must be a
/// signature that verifies, with a PE checksum it computes the same.
fn osslsigncode_verifies(dll: &Path, pem: &Path) {
    let said = run("osslsigncode", &[&"verify", &"-CAfile", &pem, &"-in", &dll]);
    let name = dll.file_name().unwrap().to_string_lossy();
    assert!(
        said.contains("Signature verification: ok"),
        "{name}:\n{said}"
    );
    assert!(
        said.contains("Number of verified signatures: 1"),
        "{name}:\n{said}"
    );
    assert!(said.contains("PE checksum   : "), "{name}:\n{said}");
    assert!(
        !said.contains("Calculated PE checksum"),
        "{name}: checksum\n{said}"
    );
    let digest = |label: &str| {
        said.lines()
            .find_map(|l| l.strip_prefix(label))
            .map(str::trim)
            .unwrap_or_else(|| panic!("{name}: no {label}\n{said}"))
            .to_owned()
    };
    assert_eq!(
        digest("Current message digest    :"),
        digest("Calculated message digest :"),
        "{name}"
    );
}

/// The certificate table of a signed PE image: its offset, and the PKCS#7 in it.
fn signature_of(image: &[u8]) -> (usize, Vec<u8>) {
    let pe = u32::from_le_bytes(image[0x3c..0x40].try_into().unwrap()) as usize;
    let optional = pe + 24;
    let directories = match u16::from_le_bytes(image[optional..optional + 2].try_into().unwrap()) {
        0x10b => optional + 96,
        _ => optional + 112,
    };
    let field = |at: usize| u32::from_le_bytes(image[at..at + 4].try_into().unwrap()) as usize;
    let (offset, size) = (field(directories + 32), field(directories + 36));
    assert_eq!(offset + size, image.len(), "the table ends the file");
    let length = field(offset);
    assert_eq!(length, size);
    let content = &image[offset + 8..offset + length];
    // The PKCS#7 is as long as its outermost header says; zeros pad it to a multiple of 8 bytes.
    let header = der::Header::decode(&mut der::SliceReader::new(content).unwrap()).unwrap();
    let end = usize::try_from((header.encoded_len().unwrap() + header.length).unwrap()).unwrap();
    assert!(
        content[end..].iter().all(|&b| b == 0),
        "zeros pad the signature"
    );
    ContentInfo::from_der(&content[..end]).expect("a PKCS#7 ContentInfo");
    (offset, content[..end].to_vec())
}

/// Where two byte strings of the same length first differ, if they do.
fn first_difference(a: &[u8], b: &[u8]) -> Option<usize> {
    a.iter().zip(b).position(|(x, y)| x != y)
}

#[test]
fn every_library_the_step_signs_passes_osslsigncode_and_the_authenticode_crate() {
    let dir = tempfile::tempdir().unwrap();
    let wine = unpack_libraries(dir.path());
    let cert = ensure_cert(&dir.path().join("data")).unwrap();
    let dlls = windows_dlls(&wine).unwrap();
    let names: Vec<PathBuf> = fs::read_dir(&dlls)
        .unwrap()
        .map(|e| e.unwrap().path())
        .collect();
    assert!(names.len() > 500, "only {} libraries", names.len());
    assert!(!runtime_signed(&wine, &cert.pem));

    let started = std::time::Instant::now();
    assert_eq!(sign_runtime(&wine, &cert).unwrap(), names.len());
    eprintln!(
        "signed {} libraries in {:.1} s",
        names.len(),
        started.elapsed().as_secs_f64()
    );

    assert!(runtime_signed(&wine, &cert.pem));
    for dll in &names {
        osslsigncode_verifies(dll, &cert.pem);
        let image = fs::read(dll).unwrap();
        let (offset, pkcs7) = signature_of(&image);
        let signature = authenticode::AuthenticodeSignature::from_bytes(&pkcs7)
            .unwrap_or_else(|e| panic!("{}: {e}", dll.display()));
        let pe = object::read::pe::PeFile64::parse(image.as_slice()).unwrap();
        let mut digest = Sha256::new();
        authenticode::authenticode_digest(&pe, &mut digest).unwrap();
        assert_eq!(
            signature.digest(),
            digest.finalize().as_slice(),
            "{}",
            dll.display()
        );
        let certificates: Vec<_> = signature.certificates().collect();
        assert_eq!(certificates.len(), 1);
        assert_eq!(
            certificates[0].to_der().unwrap(),
            fs::read(&cert.der).unwrap()
        );
        assert_eq!(offset % 8, 0);
    }
}

#[test]
fn a_library_differs_from_what_osslsigncode_makes_only_where_two_signatures_must() {
    let dir = tempfile::tempdir().unwrap();
    let unpacked = compared_libraries();
    // The certificate and key as an older ya-line made them, with `openssl`.
    let data = dir.path().join("data");
    let certs = data.join("line-signing");
    fs::create_dir_all(&certs).unwrap();
    let (pem, key) = (certs.join("cert.pem"), certs.join("key.pem"));
    run(
        "openssl",
        &[
            &"req",
            &"-x509",
            &"-newkey",
            &"rsa:2048",
            &"-days",
            &"7300",
            &"-nodes",
            &"-subj",
            &SUBJECT,
            &"-addext",
            &"extendedKeyUsage=codeSigning",
            &"-keyout",
            &key,
            &"-out",
            &pem,
        ],
    );
    let cert = ensure_cert(&data).unwrap();
    // Kept as it is: its fingerprint is the one `openssl` gives.
    let fingerprint = run(
        "openssl",
        &[&"x509", &"-noout", &"-fingerprint", &"-sha1", &"-in", &pem],
    );
    let fingerprint = fingerprint
        .split('=')
        .nth(1)
        .unwrap()
        .trim()
        .replace(':', "");
    assert_eq!(cert.thumbprint, fingerprint.to_ascii_uppercase());

    let ours = runtime_of(&dir.path().join("ours"), &unpacked, &COMPARED);
    let theirs = runtime_of(&dir.path().join("theirs"), &unpacked, &COMPARED);
    assert_eq!(sign_runtime(&ours, &cert).unwrap(), COMPARED.len());
    for name in COMPARED {
        let file = windows_dlls(&theirs).unwrap().join(name);
        let signed = file.with_extension("signed");
        run(
            "osslsigncode",
            &[
                &"sign",
                &"-certs",
                &pem,
                &"-key",
                &key,
                &"-n",
                &"Microsoft Windows",
                &"-h",
                &"sha256",
                &"-in",
                &file,
                &"-out",
                &signed,
            ],
        );
        fs::rename(&signed, &file).unwrap();
    }
    // What `osslsigncode` signed for an older ya-line is taken as signed.
    assert!(runtime_signed(&theirs, &cert.pem));

    for name in COMPARED {
        let ours = fs::read(windows_dlls(&ours).unwrap().join(name)).unwrap();
        let theirs = fs::read(windows_dlls(&theirs).unwrap().join(name)).unwrap();
        assert_eq!(ours.len(), theirs.len(), "{name}");
        let (offset, our_signature) = signature_of(&ours);
        let (their_offset, their_signature) = signature_of(&theirs);
        assert_eq!(offset, their_offset, "{name}");
        // The image and the certificate table's header are the same, but for the checksum.
        let pe = u32::from_le_bytes(ours[0x3c..0x40].try_into().unwrap()) as usize;
        let checksum = pe + 24 + 64;
        assert_eq!(
            first_difference(&ours[..checksum], &theirs[..checksum]),
            None,
            "{name}"
        );
        let rest = checksum + 4..offset + 8;
        assert_eq!(
            first_difference(&ours[rest.clone()], &theirs[rest]),
            None,
            "{name}"
        );
        // The signatures, with their signing time and RSA signature set aside, are the same.
        assert_eq!(
            normalized(&our_signature),
            normalized(&their_signature),
            "{name}"
        );
    }
}

/// A PKCS#7 signature with the two parts any two signatures differ in set to fixed values: the
/// signing time and the RSA signature, which signs it. Checks that each has them.
fn normalized(pkcs7: &[u8]) -> Vec<u8> {
    let signing_time = der::asn1::ObjectIdentifier::new_unwrap("1.2.840.113549.1.9.5");
    let info = ContentInfo::from_der(pkcs7).unwrap();
    let mut signed: SignedData = info.content.decode_as().unwrap();
    let mut signers = signed.signer_infos.0.into_vec();
    assert_eq!(signers.len(), 1);
    let signer = &mut signers[0];
    assert_eq!(signer.signature.as_bytes().len(), 256);
    signer.signature = OctetString::new(vec![0; 256]).unwrap();
    let mut attributes = signer.signed_attrs.take().unwrap().into_vec();
    let time = attributes
        .iter_mut()
        .find(|a| a.oid == signing_time)
        .expect("a signing time");
    let epoch = UtcTime::from_unix_duration(Duration::from_secs(0)).unwrap();
    time.values = SetOfVec::try_from(vec![Any::encode_from(&epoch).unwrap()]).unwrap();
    signer.signed_attrs = Some(SetOfVec::try_from(attributes).unwrap());
    signed.signer_infos.0 = SetOfVec::try_from(signers).unwrap();
    ContentInfo {
        content_type: info.content_type,
        content: Any::encode_from(&signed).unwrap(),
    }
    .to_der()
    .unwrap()
}

#[test]
fn ya_lines_certificate_is_laid_out_as_openssl_made_it_and_openssl_reads_it() {
    let dir = tempfile::tempdir().unwrap();
    let cert = ensure_cert(&dir.path().join("data")).unwrap();
    let theirs = dir.path().join("openssl");
    fs::create_dir_all(&theirs).unwrap();
    let (their_pem, their_key) = (theirs.join("cert.pem"), theirs.join("key.pem"));
    run(
        "openssl",
        &[
            &"req",
            &"-x509",
            &"-newkey",
            &"rsa:2048",
            &"-days",
            &"7300",
            &"-nodes",
            &"-subj",
            &SUBJECT,
            &"-addext",
            &"extendedKeyUsage=codeSigning",
            &"-keyout",
            &their_key,
            &"-out",
            &their_pem,
        ],
    );

    // `openssl` reads it: a root that verifies itself, whose key is the one beside it, with the
    // fingerprint ya-line recorded.
    run("openssl", &[&"verify", &"-CAfile", &cert.pem, &cert.pem]);
    let key = cert.pem.with_file_name("key.pem");
    assert_eq!(
        run("openssl", &[&"pkey", &"-in", &key, &"-pubout"]),
        run(
            "openssl",
            &[&"x509", &"-in", &cert.pem, &"-noout", &"-pubkey"]
        )
    );
    let fingerprint = run(
        "openssl",
        &[
            &"x509",
            &"-noout",
            &"-fingerprint",
            &"-sha1",
            &"-in",
            &cert.pem,
        ],
    );
    let fingerprint = fingerprint
        .split('=')
        .nth(1)
        .unwrap()
        .trim()
        .replace(':', "");
    assert_eq!(cert.thumbprint, fingerprint);

    // Laid out as `openssl req -x509` lays one out.
    let read = |pem: &Path| Certificate::from_pem(fs::read(pem).unwrap()).unwrap();
    let (ours, theirs) = (read(&cert.pem), read(&their_pem));
    let (a, b) = (&ours.tbs_certificate, &theirs.tbs_certificate);
    assert_eq!(a.version, b.version);
    assert_eq!(a.subject.to_der().unwrap(), b.subject.to_der().unwrap());
    assert_eq!(a.issuer.to_der().unwrap(), b.issuer.to_der().unwrap());
    assert_eq!(a.signature, b.signature);
    assert_eq!(ours.signature_algorithm, theirs.signature_algorithm);
    assert_eq!(
        a.subject_public_key_info.algorithm,
        b.subject_public_key_info.algorithm
    );
    assert_eq!(
        a.subject_public_key_info
            .subject_public_key
            .raw_bytes()
            .len(),
        b.subject_public_key_info
            .subject_public_key
            .raw_bytes()
            .len()
    );
    assert_eq!(a.serial_number.as_bytes().len(), 20);
    assert!((19..=20).contains(&b.serial_number.as_bytes().len()));
    let lasts = |c: &x509_cert::TbsCertificate| {
        c.validity.not_after.to_unix_duration() - c.validity.not_before.to_unix_duration()
    };
    assert_eq!(lasts(a), lasts(b));
    assert_eq!(
        a.validity.not_before.to_der().unwrap()[0],
        b.validity.not_before.to_der().unwrap()[0]
    );
    // The same extensions, in the same order and criticality; the key identifiers are each
    // certificate's own key's, made the same way.
    let extensions = |c: &x509_cert::TbsCertificate| {
        let key_id = sha1_of(c.subject_public_key_info.subject_public_key.raw_bytes());
        c.extensions
            .as_ref()
            .unwrap()
            .iter()
            .map(|e| {
                let value = e.extn_value.as_bytes().to_vec();
                (
                    e.extn_id,
                    e.critical,
                    value.windows(20).any(|w| w == key_id),
                    {
                        let mut v = value.clone();
                        if let Some(at) = v.windows(20).position(|w| w == key_id) {
                            v[at..at + 20].fill(0);
                        }
                        v
                    },
                )
            })
            .collect::<Vec<_>>()
    };
    assert_eq!(extensions(a), extensions(b));
    assert_eq!(extensions(a).len(), 4);
}

fn sha1_of(bytes: &[u8]) -> Vec<u8> {
    sha1::Sha1::digest(bytes).to_vec()
}
