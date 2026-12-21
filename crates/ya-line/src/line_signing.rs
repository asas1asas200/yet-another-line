//! Making LINE runnable under Wine (ADR 0008). LINE verifies the Authenticode
//! signatures of the Windows system libraries it loads, and Wine's carry none, so it refuses to
//! start. This signs the Runtime's libraries with a code-signing certificate ya-line keeps, so that
//! LINE finds a signature that chains to a root the Prefix trusts (the Provisioning step imports
//! the certificate there). LINE checks the copies Wine puts into the Prefix (`system32`), made when
//! the Prefix was, so the signed libraries are put in their place too. Only Wine's own files are
//! signed or replaced; LINE's are never touched (ADR 0002).
//!
//! The certificate's name is set to Microsoft's by the maintainer's decision (ADR 0008); LINE
//! checks only that a trusted signature is present, not who signed, so the name is not what makes
//! it work. ya-line makes the key, the certificate and the signatures itself, so the step needs no
//! tool on the Host: the certificate as `openssl req -x509` made it, and each signature as
//! `osslsigncode sign -h sha256` made it, which is the layout Wine's `WinVerifyTrust` reads
//! (`dlls/wintrust/softpub.c`). A failure names what failed and the kind of error only, never a
//! path, so that logs hold no user path.

use std::collections::HashMap;
use std::error::Error;
use std::fmt;
use std::fs;
use std::io::{self, Read, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use cms::cert::{CertificateChoices, IssuerAndSerialNumber};
use cms::content_info::{CmsVersion, ContentInfo};
use cms::signed_data::{
    CertificateSet, EncapsulatedContentInfo, SignedData, SignerIdentifier, SignerInfo, SignerInfos,
};
use der::asn1::{
    Any, BitString, ContextSpecific, GeneralizedTime, Ia5StringRef, ObjectIdentifier, OctetString,
    PrintableStringRef, SetOfVec, UtcTime, Utf8StringRef,
};
use der::pem::LineEnding;
use der::{
    Decode, DecodePem, Encode, EncodePem, Header, Sequence, SliceReader, Tag, TagMode, TagNumber,
};
use rsa::pkcs1::DecodeRsaPrivateKey;
use rsa::pkcs1v15::{Signature, SigningKey, VerifyingKey};
use rsa::pkcs8::{DecodePrivateKey, DecodePublicKey, EncodePrivateKey, EncodePublicKey};
use rsa::rand_core::{OsRng, RngCore};
use rsa::signature::{SignatureEncoding, Signer, Verifier};
use rsa::{RsaPrivateKey, RsaPublicKey};
use sha1::Sha1;
use sha2::{Digest, Sha256};
use x509_cert::attr::{Attribute, AttributeTypeAndValue};
use x509_cert::ext::Extension;
use x509_cert::ext::pkix::{AuthorityKeyIdentifier, BasicConstraints, ExtendedKeyUsage};
use x509_cert::name::{Name, RdnSequence, RelativeDistinguishedName};
use x509_cert::serial_number::SerialNumber;
use x509_cert::spki::{AlgorithmIdentifierOwned, SubjectPublicKeyInfoOwned};
use x509_cert::time::{Time, Validity};
use x509_cert::{Certificate, TbsCertificate, Version};

use crate::codes;
use crate::environment::find_ignore_case;
use crate::out::Failure;

/// The certificate's subject, as `openssl req -subj "/C=US/O=Microsoft Corporation/CN=Microsoft
/// Windows"` wrote it. The name is not what LINE checks (ADR 0008).
const COUNTRY: &str = "US";
const ORGANIZATION: &str = "Microsoft Corporation";
const COMMON_NAME: &str = "Microsoft Windows";
/// The program name each signature carries, as `osslsigncode -n` wrote it.
const SIGN_NAME: &str = "Microsoft Windows";
/// A library LINE checks, which tells for all of them: when it verifies against our certificate,
/// the Runtime is signed. So it is put in place last ([`libraries`]), once the others are on disk
/// ([`put_in_place`]): a run cut short leaves it as it was, and the next one starts again.
const SENTINEL: &str = "crypt32.dll";
/// The certificate lasts far longer than any Runtime, so re-signing reuses it.
const DAYS: u64 = 7300;
/// The size of the certificate's RSA key, in bits.
const KEY_BITS: usize = 2048;
/// The length of the certificate's serial number, in bytes, as `openssl` makes it.
const SERIAL_LEN: usize = 20;
/// What Wine writes after the DOS header of each library of its own. It tells them from a native
/// library installed into the Prefix, which refreshing the Prefix leaves alone.
const BUILTIN_MARK: &[u8] = b"Wine builtin DLL";
/// How far into a file Wine's mark is looked for.
const MARK_WITHIN: u64 = 128;

/// `SpcPeImageData` as `osslsigncode` writes it: the flag "include resources", and the file link
/// "<<<Obsolete>>>", a BMPString, which Authenticode keeps there for compatibility.
const PE_IMAGE_DATA: [u8; 40] = [
    0x30, 0x26, 0x03, 0x02, 0x07, 0x80, 0xa0, 0x20, 0xa2, 0x1e, 0x80, 0x1c, //
    0x00, b'<', 0x00, b'<', 0x00, b'<', 0x00, b'O', 0x00, b'b', 0x00, b's', 0x00, b'o', //
    0x00, b'l', 0x00, b'e', 0x00, b't', 0x00, b'e', 0x00, b'>', 0x00, b'>', 0x00, b'>',
];
/// `WIN_CERTIFICATE`'s revision and type for an Authenticode signature: revision 2.0, a PKCS#7
/// SignedData.
const WIN_CERT_REVISION_2_0: u16 = 0x0200;
const WIN_CERT_TYPE_PKCS_SIGNED_DATA: u16 = 0x0002;
/// The length of `WIN_CERTIFICATE`'s header: its length, revision and type.
const WIN_CERT_HEADER: usize = 8;
/// The security directory's place among a PE image's data directories: the certificate table's.
const SECURITY_DIRECTORY: usize = 4;
/// Why a library's signature is not one this module reads.
const NOT_AUTHENTICODE: &str = "its signature is not an Authenticode signature ya-line reads";

/// The object identifiers of what the certificate and the signatures hold.
mod oid {
    use der::asn1::ObjectIdentifier as Oid;

    pub const COUNTRY: Oid = Oid::new_unwrap("2.5.4.6");
    pub const ORGANIZATION: Oid = Oid::new_unwrap("2.5.4.10");
    pub const COMMON_NAME: Oid = Oid::new_unwrap("2.5.4.3");
    pub const SUBJECT_KEY_IDENTIFIER: Oid = Oid::new_unwrap("2.5.29.14");
    pub const AUTHORITY_KEY_IDENTIFIER: Oid = Oid::new_unwrap("2.5.29.35");
    pub const BASIC_CONSTRAINTS: Oid = Oid::new_unwrap("2.5.29.19");
    pub const EXTENDED_KEY_USAGE: Oid = Oid::new_unwrap("2.5.29.37");
    pub const CODE_SIGNING: Oid = Oid::new_unwrap("1.3.6.1.5.5.7.3.3");
    pub const RSA_ENCRYPTION: Oid = Oid::new_unwrap("1.2.840.113549.1.1.1");
    pub const SHA256_WITH_RSA_ENCRYPTION: Oid = Oid::new_unwrap("1.2.840.113549.1.1.11");
    pub const SHA256: Oid = Oid::new_unwrap("2.16.840.1.101.3.4.2.1");
    pub const SIGNED_DATA: Oid = Oid::new_unwrap("1.2.840.113549.1.7.2");
    pub const CONTENT_TYPE: Oid = Oid::new_unwrap("1.2.840.113549.1.9.3");
    pub const MESSAGE_DIGEST: Oid = Oid::new_unwrap("1.2.840.113549.1.9.4");
    pub const SIGNING_TIME: Oid = Oid::new_unwrap("1.2.840.113549.1.9.5");
    pub const SPC_INDIRECT_DATA: Oid = Oid::new_unwrap("1.3.6.1.4.1.311.2.1.4");
    pub const SPC_STATEMENT_TYPE: Oid = Oid::new_unwrap("1.3.6.1.4.1.311.2.1.11");
    pub const SPC_SP_OPUS_INFO: Oid = Oid::new_unwrap("1.3.6.1.4.1.311.2.1.12");
    pub const SPC_PE_IMAGE_DATA: Oid = Oid::new_unwrap("1.3.6.1.4.1.311.2.1.15");
    pub const INDIVIDUAL_CODE_SIGNING: Oid = Oid::new_unwrap("1.3.6.1.4.1.311.2.1.21");
}

/// Authenticode's `SpcIndirectDataContent`: what a signature signs, the image's digest.
#[derive(Clone, Debug, Eq, PartialEq, Sequence)]
struct IndirectData {
    data: TypeAndValue,
    message_digest: DigestInfo,
}

/// Authenticode's `SpcAttributeTypeAndOptionalValue`, here always an `SpcPeImageData`.
#[derive(Clone, Debug, Eq, PartialEq, Sequence)]
struct TypeAndValue {
    kind: ObjectIdentifier,
    value: Any,
}

/// `DigestInfo`: the image's digest, with its algorithm.
#[derive(Clone, Debug, Eq, PartialEq, Sequence)]
struct DigestInfo {
    algorithm: AlgorithmIdentifierOwned,
    digest: OctetString,
}

/// ya-line's code-signing certificate and its key, kept under the data directory so that they are
/// stable across Runtime changes: a Prefix that trusts the certificate keeps working when a new
/// Runtime is signed with it.
pub struct Cert {
    pub pem: PathBuf,
    pub der: PathBuf,
    /// Its SHA-1 fingerprint, uppercase hexadecimal without separators.
    pub thumbprint: String,
    certificate: Certificate,
    signer: SigningKey<Sha256>,
}

impl fmt::Debug for Cert {
    /// Without the key, which no log holds.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Cert")
            .field("pem", &self.pem)
            .field("der", &self.der)
            .field("thumbprint", &self.thumbprint)
            .finish_non_exhaustive()
    }
}

/// Where the certificate is kept.
pub fn cert_dir(data: &Path) -> PathBuf {
    data.join("line-signing")
}

/// The fingerprint of the certificate ya-line keeps, read from the file it is cached in; `None`
/// before the certificate is made. A quick read, for the step's check.
pub fn stored_thumbprint(data: &Path) -> Option<String> {
    let text = fs::read_to_string(cert_dir(data).join("thumbprint")).ok()?;
    let text = text.trim();
    (!text.is_empty()).then(|| text.to_owned())
}

/// The directory of the Runtime's 64-bit Windows libraries (LINE is 64-bit), from its `wine`.
pub fn windows_dlls(wine: &Path) -> Option<PathBuf> {
    Some(wine.parent()?.parent()?.join("lib/wine/x86_64-windows"))
}

fn fail(reason: impl Into<String>) -> Failure {
    Failure::new(codes::PROVISION_LINE_FAILED, reason.into())
}

/// Makes ya-line's certificate if it is not there yet, or if what is there cannot be read or its
/// key does not belong to it, and gives it. A certificate `openssl` made for an older ya-line is
/// kept as it is, so a Prefix that trusts it keeps trusting what is signed now. The fingerprint is
/// cached beside it for the step's check to read quickly.
pub fn ensure_cert(data: &Path) -> Result<Cert, Failure> {
    let dir = cert_dir(data);
    fs::create_dir_all(&dir).map_err(|e| fail(format!("the signing directory: {}", e.kind())))?;
    let (pem, key_file, der) = (
        dir.join("cert.pem"),
        dir.join("key.pem"),
        dir.join("cert.der"),
    );
    let (der_bytes, certificate, key) = match read_kept(&pem, &key_file) {
        Some(kept) => kept,
        None => {
            let key = RsaPrivateKey::new(&mut OsRng, KEY_BITS)
                .map_err(|_| fail("the signing key could not be made"))?;
            let certificate = self_signed(&key, SystemTime::now())
                .map_err(|_| fail("the certificate could not be made"))?;
            let key_pem = key
                .to_pkcs8_pem(LineEnding::LF)
                .map_err(|_| fail("the signing key could not be written out"))?;
            let cert_pem = certificate
                .to_pem(LineEnding::LF)
                .map_err(|_| fail("the certificate could not be written out"))?;
            let der_bytes = certificate
                .to_der()
                .map_err(|_| fail("the certificate could not be written out"))?;
            // The key first: a certificate whose key is not beside it is made again, not used.
            write_file(&key_file, key_pem.as_bytes(), 0o600, "the signing key")?;
            write_file(&pem, cert_pem.as_bytes(), 0o644, "the certificate")?;
            (der_bytes, certificate, key)
        }
    };
    if fs::read(&der).ok().as_deref() != Some(der_bytes.as_slice()) {
        write_file(&der, &der_bytes, 0o644, "the certificate")?;
    }
    let thumbprint = upper_hex(&Sha1::digest(&der_bytes));
    if stored_thumbprint(data).as_deref() != Some(thumbprint.as_str()) {
        write_file(
            &dir.join("thumbprint"),
            thumbprint.as_bytes(),
            0o644,
            "the fingerprint file",
        )?;
    }
    Ok(Cert {
        pem,
        der,
        thumbprint,
        certificate,
        signer: SigningKey::new(key),
    })
}

/// The certificate kept in `pem`, as its bytes and read, and the key kept in `key`: when both can
/// be read and the key is the certificate's. The key may be PKCS#8, as ya-line and `openssl` 1.0
/// and later write it, or PKCS#1, as older `openssl` did.
fn read_kept(pem: &Path, key: &Path) -> Option<(Vec<u8>, Certificate, RsaPrivateKey)> {
    let file = fs::read(pem).ok()?;
    let (label, der) = der::pem::decode_vec(&file).ok()?;
    if label != "CERTIFICATE" {
        return None;
    }
    let certificate = Certificate::from_der(&der).ok()?;
    let text = fs::read_to_string(key).ok()?;
    let key = RsaPrivateKey::from_pkcs8_pem(&text)
        .or_else(|_| RsaPrivateKey::from_pkcs1_pem(&text))
        .ok()?;
    let public = key.to_public_key().to_public_key_der().ok()?;
    let theirs = certificate
        .tbs_certificate
        .subject_public_key_info
        .to_der()
        .ok()?;
    (public.as_bytes() == theirs.as_slice()).then_some((der, certificate, key))
}

/// A self-signed certificate for code signing with `key`, as `openssl req -x509 -newkey rsa:2048
/// -days 7300 -addext extendedKeyUsage=codeSigning` makes one: valid from `now` for [`DAYS`], a
/// random serial number, and besides the use for code signing the extensions `openssl`'s
/// configuration adds, the key's identifier, the authority's (the same key's) and that it is a CA.
fn self_signed(key: &RsaPrivateKey, now: SystemTime) -> Result<Certificate, Box<dyn Error>> {
    let public = key.to_public_key().to_public_key_der()?;
    let spki = SubjectPublicKeyInfoOwned::from_der(public.as_bytes())?;
    // As `subjectKeyIdentifier=hash`: the SHA-1 of the public key's bits.
    let key_id = OctetString::new(Sha1::digest(spki.subject_public_key.raw_bytes()).to_vec())?;
    let mut serial = [0u8; SERIAL_LEN];
    OsRng.fill_bytes(&mut serial);
    // Positive, and with a first byte that is not zero, so that it takes all SERIAL_LEN bytes.
    serial[0] = (serial[0] & 0x3f) | 0x40;
    let name = subject()?;
    let algorithm = AlgorithmIdentifierOwned {
        oid: oid::SHA256_WITH_RSA_ENCRYPTION,
        parameters: Some(Any::null()),
    };
    let tbs = TbsCertificate {
        version: Version::V3,
        serial_number: SerialNumber::new(&serial)?,
        signature: algorithm.clone(),
        issuer: name.clone(),
        validity: Validity {
            not_before: time(now)?,
            not_after: time(now + Duration::from_secs(DAYS * 24 * 60 * 60))?,
        },
        subject: name,
        subject_public_key_info: spki,
        issuer_unique_id: None,
        subject_unique_id: None,
        extensions: Some(vec![
            extension(oid::SUBJECT_KEY_IDENTIFIER, false, &key_id)?,
            extension(
                oid::AUTHORITY_KEY_IDENTIFIER,
                false,
                &AuthorityKeyIdentifier {
                    key_identifier: Some(key_id.clone()),
                    authority_cert_issuer: None,
                    authority_cert_serial_number: None,
                },
            )?,
            extension(
                oid::BASIC_CONSTRAINTS,
                true,
                &BasicConstraints {
                    ca: true,
                    path_len_constraint: None,
                },
            )?,
            extension(
                oid::EXTENDED_KEY_USAGE,
                false,
                &ExtendedKeyUsage(vec![oid::CODE_SIGNING]),
            )?,
        ]),
    };
    let signature = SigningKey::<Sha256>::new(key.clone()).try_sign(&tbs.to_der()?)?;
    Ok(Certificate {
        tbs_certificate: tbs,
        signature_algorithm: algorithm,
        signature: BitString::from_bytes(&signature.to_vec())?,
    })
}

/// The certificate's subject and issuer: its country, organization and common name, in that order,
/// the country a PrintableString and the others UTF8Strings, as `openssl -subj` writes them.
fn subject() -> der::Result<Name> {
    let part = |kind: ObjectIdentifier, value: Any| -> der::Result<RelativeDistinguishedName> {
        Ok(RelativeDistinguishedName(SetOfVec::try_from(vec![
            AttributeTypeAndValue { oid: kind, value },
        ])?))
    };
    Ok(RdnSequence(vec![
        part(
            oid::COUNTRY,
            Any::encode_from(&PrintableStringRef::new(COUNTRY)?)?,
        )?,
        part(
            oid::ORGANIZATION,
            Any::encode_from(&Utf8StringRef::new(ORGANIZATION)?)?,
        )?,
        part(
            oid::COMMON_NAME,
            Any::encode_from(&Utf8StringRef::new(COMMON_NAME)?)?,
        )?,
    ]))
}

/// A time in a certificate or a signature: a UTCTime until 2049 and a GeneralizedTime from 2050 on,
/// as RFC 5280 and RFC 5652 have it.
fn time(at: SystemTime) -> der::Result<Time> {
    UtcTime::from_system_time(at)
        .map(Time::UtcTime)
        .or_else(|_| GeneralizedTime::from_system_time(at).map(Time::GeneralTime))
}

fn extension(id: ObjectIdentifier, critical: bool, value: &impl Encode) -> der::Result<Extension> {
    Ok(Extension {
        extn_id: id,
        critical,
        extn_value: OctetString::new(value.to_der()?)?,
    })
}

fn upper_hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02X}")).collect()
}

/// Writes `bytes` to `path` through a draft beside it that has `mode` from the start, renamed into
/// place. A failure names `what` and the kind of error only.
fn write_file(path: &Path, bytes: &[u8], mode: u32, what: &str) -> Result<(), Failure> {
    let draft = draft_of(path);
    // A draft an interrupted run left keeps its mode when opened, so it goes first.
    let _ = fs::remove_file(&draft);
    let result = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(mode)
        .open(&draft)
        .and_then(|mut file| {
            file.write_all(bytes)?;
            file.sync_all()
        })
        .and_then(|()| fs::rename(&draft, path));
    if result.is_err() {
        let _ = fs::remove_file(&draft);
    }
    result.map_err(|e| fail(format!("{what}: {}", e.kind())))
}

/// Whether the Runtime's libraries carry a signature that chains to ya-line's certificate: told
/// from one library LINE checks. A Runtime that was replaced brings unsigned libraries, so this
/// turns false and the step signs again.
pub fn runtime_signed(wine: &Path, cert_pem: &Path) -> bool {
    let Some(sentinel) = windows_dlls(wine).map(|d| d.join(SENTINEL)) else {
        return false;
    };
    let Some(certificate) = fs::read(cert_pem)
        .ok()
        .and_then(|pem| Certificate::from_pem(pem).ok())
    else {
        return false;
    };
    fs::read(sentinel).is_ok_and(|image| verify_image(&image, &certificate).is_ok())
}

/// Signs every Windows library of the Runtime with ya-line's certificate, and gives how many. Each
/// is signed to a draft beside it and renamed over it, so a process that has the old one mapped
/// keeps it and a new start gets the signed one.
pub fn sign_runtime(wine: &Path, cert: &Cert) -> Result<usize, Failure> {
    let libraries = libraries(wine)?;
    for library in &libraries {
        sign_one(library, cert)?;
    }
    Ok(libraries.len())
}

/// The Runtime's Windows libraries, the [`SENTINEL`] last.
fn libraries(wine: &Path) -> Result<Vec<PathBuf>, Failure> {
    let dir =
        windows_dlls(wine).ok_or_else(|| fail("the Runtime's library directory was not found"))?;
    let mut libraries = Vec::new();
    for entry in
        fs::read_dir(&dir).map_err(|e| fail(format!("the Runtime's libraries: {}", e.kind())))?
    {
        let path = entry
            .map_err(|e| fail(format!("a Runtime library: {}", e.kind())))?
            .path();
        if is_library(&path) {
            libraries.push(path);
        }
    }
    libraries.sort_by_key(|path| is_sentinel(path));
    Ok(libraries)
}

/// Signs one library of the Runtime. A failure names the library, one of Wine's, by its file name.
fn sign_one(dll: &Path, cert: &Cert) -> Result<(), Failure> {
    let name = dll
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let image = fs::read(dll).map_err(|e| fail(format!("reading {name}: {}", e.kind())))?;
    let signed = sign_image(image, cert, SystemTime::now())
        .map_err(|why| fail(format!("signing {name}: {why}")))?;
    put_in_place(dll, |draft| fs::write(draft, signed))
        .map_err(|e| fail(format!("replacing a signed library: {}", e.kind())))
}

/// `image` signed with `cert` at `at`, as `osslsigncode sign -h sha256` signs it: a signature made
/// before goes, as `osslsigncode` replaces it; the image is padded with zeros to a multiple of 8
/// bytes, the padding a part of what is signed; the signature follows in a `WIN_CERTIFICATE`,
/// padded likewise, which the security directory names and which ends the file, where Wine looks
/// for it; and the image's checksum is set for what it holds now.
fn sign_image(mut image: Vec<u8>, cert: &Cert, at: SystemTime) -> Result<Vec<u8>, &'static str> {
    let layout = PeLayout::of(&image)?;
    if let Some((offset, _)) = layout.table(&image)? {
        image.truncate(offset);
    }
    layout.set_table(&mut image, 0, 0);
    image.resize(image.len().next_multiple_of(8), 0);
    let digest = layout.digest(&image, image.len());
    let signature =
        signed_data(&digest, cert, at).map_err(|_| "the signature could not be made")?;
    let offset = image.len();
    let size = (WIN_CERT_HEADER + signature.len()).next_multiple_of(8);
    let (Ok(offset32), Ok(size32), Ok(_)) = (
        u32::try_from(offset),
        u32::try_from(size),
        u32::try_from(offset + size),
    ) else {
        return Err("the library is too large to sign");
    };
    image.extend_from_slice(&size32.to_le_bytes());
    image.extend_from_slice(&WIN_CERT_REVISION_2_0.to_le_bytes());
    image.extend_from_slice(&WIN_CERT_TYPE_PKCS_SIGNED_DATA.to_le_bytes());
    image.extend_from_slice(&signature);
    image.resize(offset + size, 0);
    layout.set_table(&mut image, offset32, size32);
    layout.set_checksum(&mut image);
    Ok(image)
}

/// The PKCS#7 SignedData of an Authenticode signature over an image's `digest`, made at `at`, as
/// `osslsigncode sign -h sha256 -n NAME` makes it: SignedData and SignerInfo of version 1; the
/// content an `SpcIndirectDataContent` with the digest; the certificate; and the signed attributes
/// content type, signing time, statement type (individual code signing), program name and message
/// digest, signed with RSA and SHA-256.
fn signed_data(digest: &[u8], cert: &Cert, at: SystemTime) -> Result<Vec<u8>, Box<dyn Error>> {
    let sha256 = AlgorithmIdentifierOwned {
        oid: oid::SHA256,
        parameters: Some(Any::null()),
    };
    let content = Any::encode_from(&IndirectData {
        data: TypeAndValue {
            kind: oid::SPC_PE_IMAGE_DATA,
            value: Any::from_der(&PE_IMAGE_DATA)?,
        },
        message_digest: DigestInfo {
            algorithm: sha256.clone(),
            digest: OctetString::new(digest)?,
        },
    })?;
    let attributes = SetOfVec::try_from(vec![
        attribute(
            oid::CONTENT_TYPE,
            Any::encode_from(&oid::SPC_INDIRECT_DATA)?,
        )?,
        attribute(oid::SIGNING_TIME, Any::encode_from(&time(at)?)?)?,
        attribute(
            oid::SPC_STATEMENT_TYPE,
            Any::encode_from(&vec![oid::INDIVIDUAL_CODE_SIGNING])?,
        )?,
        attribute(oid::SPC_SP_OPUS_INFO, opus_info(SIGN_NAME)?)?,
        attribute(
            oid::MESSAGE_DIGEST,
            Any::encode_from(&content_digest(&content)?)?,
        )?,
    ])?;
    let signature = cert.signer.try_sign(&attributes.to_der()?)?;
    let tbs = &cert.certificate.tbs_certificate;
    let signer = SignerInfo {
        version: CmsVersion::V1,
        sid: SignerIdentifier::IssuerAndSerialNumber(IssuerAndSerialNumber {
            issuer: tbs.issuer.clone(),
            serial_number: tbs.serial_number.clone(),
        }),
        digest_alg: sha256.clone(),
        signed_attrs: Some(attributes),
        signature_algorithm: AlgorithmIdentifierOwned {
            oid: oid::RSA_ENCRYPTION,
            parameters: Some(Any::null()),
        },
        signature: OctetString::new(signature.to_vec())?,
        unsigned_attrs: None,
    };
    let signed = SignedData {
        version: CmsVersion::V1,
        digest_algorithms: SetOfVec::try_from(vec![sha256])?,
        encap_content_info: EncapsulatedContentInfo {
            econtent_type: oid::SPC_INDIRECT_DATA,
            econtent: Some(content),
        },
        certificates: Some(CertificateSet(SetOfVec::try_from(vec![
            CertificateChoices::Certificate(cert.certificate.clone()),
        ])?)),
        crls: None,
        signer_infos: SignerInfos(SetOfVec::try_from(vec![signer])?),
    };
    Ok(ContentInfo {
        content_type: oid::SIGNED_DATA,
        content: Any::encode_from(&signed)?,
    }
    .to_der()?)
}

/// The message digest of a signature's content: as PKCS#7 (RFC 2315) has it, which Authenticode
/// follows, the SHA-256 of the content's value, without its tag and length.
fn content_digest(content: &Any) -> der::Result<OctetString> {
    OctetString::new(Sha256::digest(content.value()).to_vec())
}

fn attribute(kind: ObjectIdentifier, value: Any) -> der::Result<Attribute> {
    Ok(Attribute {
        oid: kind,
        values: SetOfVec::try_from(vec![value])?,
    })
}

/// `SpcSpOpusInfo` with a program name only, as `osslsigncode -n NAME` writes it: a SEQUENCE that
/// holds `[0] EXPLICIT SpcString`, the name an `[1] IMPLICIT IA5String`.
fn opus_info(name: &str) -> der::Result<Any> {
    let name = ContextSpecific {
        tag_number: TagNumber::N1,
        tag_mode: TagMode::Implicit,
        value: Ia5StringRef::new(name)?,
    };
    let program = ContextSpecific {
        tag_number: TagNumber::N0,
        tag_mode: TagMode::Explicit,
        value: name,
    };
    Any::new(Tag::Sequence, program.to_der()?)
}

/// Whether `image` carries a signature by `certificate`'s key over what the image holds now,
/// checked as Wine's `WinVerifyTrust` checks one: the signature where Wine looks for it, the
/// image's digest in it, the digest of the signed content, and the signature over the signed
/// attributes. The reason it does not, when it does not.
fn verify_image(image: &[u8], certificate: &Certificate) -> Result<(), &'static str> {
    let layout = PeLayout::of(image)?;
    let (offset, _) = layout.table(image)?.ok_or("it is not signed")?;
    let table = &image[offset..];
    let length = u32_at(table, 0).and_then(|n| usize::try_from(n).ok());
    let Some(length) = length.filter(|n| (WIN_CERT_HEADER..=table.len()).contains(n)) else {
        return Err(NOT_AUTHENTICODE);
    };
    if u16_at(table, 4) != Some(WIN_CERT_REVISION_2_0)
        || u16_at(table, 6) != Some(WIN_CERT_TYPE_PKCS_SIGNED_DATA)
    {
        return Err(NOT_AUTHENTICODE);
    }
    let pkcs7 = without_padding(&table[WIN_CERT_HEADER..length]).ok_or(NOT_AUTHENTICODE)?;
    let content_info = ContentInfo::from_der(pkcs7).map_err(|_| NOT_AUTHENTICODE)?;
    if content_info.content_type != oid::SIGNED_DATA {
        return Err(NOT_AUTHENTICODE);
    }
    let signed: SignedData = content_info
        .content
        .decode_as()
        .map_err(|_| NOT_AUTHENTICODE)?;
    let content = signed
        .encap_content_info
        .econtent
        .as_ref()
        .filter(|_| signed.encap_content_info.econtent_type == oid::SPC_INDIRECT_DATA)
        .ok_or(NOT_AUTHENTICODE)?;
    let indirect: IndirectData = content.decode_as().map_err(|_| NOT_AUTHENTICODE)?;
    if indirect.message_digest.algorithm.oid != oid::SHA256 {
        return Err(NOT_AUTHENTICODE);
    }
    if indirect.message_digest.digest.as_bytes() != layout.digest(image, offset).as_slice() {
        return Err("it changed after it was signed");
    }
    let [signer] = signed.signer_infos.0.as_slice() else {
        return Err(NOT_AUTHENTICODE);
    };
    let tbs = &certificate.tbs_certificate;
    let ours = SignerIdentifier::IssuerAndSerialNumber(IssuerAndSerialNumber {
        issuer: tbs.issuer.clone(),
        serial_number: tbs.serial_number.clone(),
    });
    if signer.sid != ours {
        return Err("it is signed with another certificate");
    }
    if signer.digest_alg.oid != oid::SHA256
        || ![oid::RSA_ENCRYPTION, oid::SHA256_WITH_RSA_ENCRYPTION]
            .contains(&signer.signature_algorithm.oid)
    {
        return Err(NOT_AUTHENTICODE);
    }
    let attributes = signer.signed_attrs.as_ref().ok_or(NOT_AUTHENTICODE)?;
    let content_type = Any::encode_from(&oid::SPC_INDIRECT_DATA).map_err(|_| NOT_AUTHENTICODE)?;
    let digest = content_digest(content)
        .and_then(|d| Any::encode_from(&d))
        .map_err(|_| NOT_AUTHENTICODE)?;
    if only_value(attributes, oid::CONTENT_TYPE) != Some(&content_type)
        || only_value(attributes, oid::MESSAGE_DIGEST) != Some(&digest)
    {
        return Err("its signed content is not what it signed");
    }
    let public = tbs
        .subject_public_key_info
        .to_der()
        .ok()
        .and_then(|spki| RsaPublicKey::from_public_key_der(&spki).ok())
        .ok_or("the certificate's key is not an RSA key")?;
    let signature =
        Signature::try_from(signer.signature.as_bytes()).map_err(|_| NOT_AUTHENTICODE)?;
    let signed_attributes = attributes.to_der().map_err(|_| NOT_AUTHENTICODE)?;
    VerifyingKey::<Sha256>::new(public)
        .verify(&signed_attributes, &signature)
        .map_err(|_| "its signature does not verify")
}

/// The one value of the one attribute of `kind`; `None` when there is not exactly one of each.
fn only_value(attributes: &SetOfVec<Attribute>, kind: ObjectIdentifier) -> Option<&Any> {
    let mut found = attributes.iter().filter(|a| a.oid == kind);
    let attribute = found.next()?;
    if found.next().is_some() {
        return None;
    }
    match attribute.values.as_slice() {
        [value] => Some(value),
        _ => None,
    }
}

/// The DER value at the start of `bytes`, when only zeros follow it, the padding of a certificate
/// entry.
fn without_padding(bytes: &[u8]) -> Option<&[u8]> {
    let header = Header::decode(&mut SliceReader::new(bytes).ok()?).ok()?;
    let length = (header.encoded_len().ok()? + header.length).ok()?;
    let (value, padding) = bytes.split_at_checked(usize::try_from(length).ok()?)?;
    padding.iter().all(|&b| b == 0).then_some(value)
}

/// Where a PE image keeps the two fields Authenticode leaves out of its digest: its checksum, and
/// the security directory's entry, which gives the certificate table's file offset and size.
#[derive(Debug, Clone, Copy)]
struct PeLayout {
    checksum: usize,
    security: usize,
}

impl PeLayout {
    /// The layout of `image`, a PE32 or PE32+ image with a security directory.
    fn of(image: &[u8]) -> Result<Self, &'static str> {
        const NOT_PE: &str = "it is not a PE image";
        if image.get(..2) != Some(b"MZ".as_slice()) {
            return Err(NOT_PE);
        }
        let pe = u32_at(image, 0x3c)
            .and_then(|at| usize::try_from(at).ok())
            .filter(|&at| at <= image.len())
            .ok_or(NOT_PE)?;
        if image.get(pe..pe + 4) != Some(b"PE\0\0".as_slice()) {
            return Err(NOT_PE);
        }
        let optional = pe + 24;
        let optional_len = u16_at(image, pe + 20).map(usize::from).ok_or(NOT_PE)?;
        // The places of the number of data directories and of the first one, in PE32 and PE32+.
        let (count, directories) = match u16_at(image, optional) {
            Some(0x10b) => (optional + 92, optional + 96),
            Some(0x20b) => (optional + 108, optional + 112),
            _ => return Err(NOT_PE),
        };
        let security = directories + SECURITY_DIRECTORY * 8;
        let counted = u32_at(image, count)
            .and_then(|n| usize::try_from(n).ok())
            .is_some_and(|n| n > SECURITY_DIRECTORY);
        if !counted || security + 8 > optional + optional_len || security + 8 > image.len() {
            return Err("it has no security directory");
        }
        Ok(Self {
            checksum: optional + 64,
            security,
        })
    }

    /// The certificate table the security directory names, as its offset and size: `None` when
    /// there is none, and an error when it is not where Wine looks for one, after the headers and
    /// ending the file.
    fn table(&self, image: &[u8]) -> Result<Option<(usize, usize)>, &'static str> {
        let field = |at| u32_at(image, at).and_then(|n| usize::try_from(n).ok());
        let (Some(offset), Some(size)) = (field(self.security), field(self.security + 4)) else {
            return Err("it has no security directory");
        };
        if (offset, size) == (0, 0) {
            return Ok(None);
        }
        if offset < self.security + 8 || offset.checked_add(size) != Some(image.len()) {
            return Err("its signature is not at the end of the file");
        }
        Ok(Some((offset, size)))
    }

    fn set_table(&self, image: &mut [u8], offset: u32, size: u32) {
        image[self.security..self.security + 4].copy_from_slice(&offset.to_le_bytes());
        image[self.security + 4..self.security + 8].copy_from_slice(&size.to_le_bytes());
    }

    /// The image's Authenticode digest as Wine computes it (`SOFTPUB_HashPEFile`), and as
    /// `osslsigncode` does: the SHA-256 of the image up to `end`, the certificate table's start,
    /// without its checksum and its security directory's entry.
    fn digest(&self, image: &[u8], end: usize) -> [u8; 32] {
        let mut hasher = Sha256::new();
        hasher.update(&image[..self.checksum]);
        hasher.update(&image[self.checksum + 4..self.security]);
        hasher.update(&image[self.security + 8..end]);
        hasher.finalize().into()
    }

    /// Sets the image's checksum to the one Windows' `CheckSumMappedFile` computes: the sum of its
    /// 16-bit words with the carries folded back in, the checksum taken as zero, plus its length.
    /// The image is no longer than `u32::MAX` bytes.
    fn set_checksum(&self, image: &mut [u8]) {
        image[self.checksum..self.checksum + 4].fill(0);
        let mut sum: u32 = 0;
        for word in image.chunks(2) {
            sum += u32::from(u16::from_le_bytes([
                word[0],
                word.get(1).copied().unwrap_or(0),
            ]));
            sum = (sum & 0xffff) + (sum >> 16);
        }
        let length = u32::try_from(image.len()).unwrap_or(u32::MAX);
        image[self.checksum..self.checksum + 4]
            .copy_from_slice(&sum.wrapping_add(length).to_le_bytes());
    }
}

fn u16_at(bytes: &[u8], at: usize) -> Option<u16> {
    let field = bytes.get(at..at.checked_add(2)?)?;
    Some(u16::from_le_bytes(field.try_into().ok()?))
}

fn u32_at(bytes: &[u8], at: usize) -> Option<u32> {
    let field = bytes.get(at..at.checked_add(4)?)?;
    Some(u32::from_le_bytes(field.try_into().ok()?))
}

/// The Prefix's folder of 64-bit system libraries, where Wine puts copies of the Runtime's.
pub fn prefix_system32(prefix: &Path) -> PathBuf {
    prefix.join("drive_c/windows/system32")
}

/// Whether the Prefix holds the Runtime's own file of a library LINE checks. Wine copies the
/// Runtime's libraries into the Prefix when it makes or updates it, and LINE checks those copies:
/// a copy made before the Runtime was signed carries no signature.
pub fn prefix_current(wine: &Path, prefix: &Path) -> bool {
    let Some(theirs) = windows_dlls(wine).map(|dir| dir.join(SENTINEL)) else {
        return false;
    };
    find_ignore_case(&prefix_system32(prefix), SENTINEL)
        .is_some_and(|ours| same_contents(&theirs, &ours))
}

/// Puts the Runtime's libraries in place of the Prefix's copies of them that differ, as Wine does
/// when it updates a Prefix, and gives how many. Only Wine's own libraries are replaced: a file
/// without Wine's mark, such as a native library installed into the Prefix, is left alone. Each is
/// copied to a draft beside the copy and renamed over it, so the copy keeps its name.
pub fn refresh_prefix(wine: &Path, prefix: &Path) -> Result<usize, Failure> {
    let copies: HashMap<String, PathBuf> = fs::read_dir(prefix_system32(prefix))
        .map_err(|e| fail(format!("the Prefix's libraries: {}", e.kind())))?
        .filter_map(Result::ok)
        .map(|e| {
            (
                e.file_name().to_string_lossy().to_ascii_lowercase(),
                e.path(),
            )
        })
        .collect();
    let mut refreshed = 0;
    for theirs in libraries(wine)? {
        let name = theirs
            .file_name()
            .map(|n| n.to_string_lossy().to_ascii_lowercase());
        let Some(ours) = name.and_then(|n| copies.get(&n)) else {
            continue;
        };
        if is_wine_builtin(ours) && !same_contents(&theirs, ours) {
            put_in_place(ours, |draft| fs::copy(&theirs, draft).map(drop))
                .map_err(|e| fail(format!("refreshing a library of the Prefix: {}", e.kind())))?;
            refreshed += 1;
        }
    }
    Ok(refreshed)
}

fn is_library(path: &Path) -> bool {
    path.extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("dll"))
}

fn is_sentinel(path: &Path) -> bool {
    path.file_name()
        .is_some_and(|n| n.eq_ignore_ascii_case(SENTINEL))
}

/// Whether the file carries Wine's mark near its start, as Wine's own libraries do.
fn is_wine_builtin(path: &Path) -> bool {
    let mut head = Vec::new();
    fs::File::open(path)
        .and_then(|file| file.take(MARK_WITHIN).read_to_end(&mut head))
        .is_ok_and(|_| head.windows(BUILTIN_MARK.len()).any(|w| w == BUILTIN_MARK))
}

/// Whether two files hold the same bytes; false when either cannot be read.
fn same_contents(a: &Path, b: &Path) -> bool {
    let same_length = match (fs::metadata(a), fs::metadata(b)) {
        (Ok(a), Ok(b)) => a.len() == b.len(),
        _ => false,
    };
    same_length && matches!((fs::read(a), fs::read(b)), (Ok(a), Ok(b)) if a == b)
}

/// Puts what `write` writes in the place of `library`, through a draft beside it renamed over it.
/// Before the [`SENTINEL`] is, everything written so far goes to the disk, its own draft too, so
/// that a power cut cannot leave it in place without the others.
fn put_in_place(library: &Path, write: impl FnOnce(&Path) -> io::Result<()>) -> io::Result<()> {
    let draft = draft_of(library);
    let result = write(&draft).and_then(|()| {
        if is_sentinel(library)
            && let Ok(handle) = fs::File::open(&draft)
        {
            let _ = rustix::fs::syncfs(&handle);
        }
        fs::rename(&draft, library)
    });
    if result.is_err() {
        let _ = fs::remove_file(&draft);
    }
    result
}

/// The draft a file is written to before it is renamed over the file.
fn draft_of(path: &Path) -> PathBuf {
    let mut draft = path.as_os_str().to_owned();
    draft.push(".signing");
    PathBuf::from(draft)
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::PermissionsExt;
    use std::sync::OnceLock;

    use der::Tagged;
    use rsa::pkcs1::EncodeRsaPrivateKey;

    use super::*;

    #[test]
    fn the_runtime_library_directory_is_beside_the_wine_binary() {
        let wine = Path::new("/runtimes/kron4ek/bin/wine");
        assert_eq!(
            windows_dlls(wine).unwrap(),
            Path::new("/runtimes/kron4ek/lib/wine/x86_64-windows")
        );
        assert_eq!(windows_dlls(Path::new("wine")), None);
    }

    /// A library as Wine writes its own: Wine's mark after the DOS header, then `tag`.
    fn builtin(tag: &str) -> Vec<u8> {
        let mut bytes = b"MZ".to_vec();
        bytes.resize(64, 0);
        bytes.extend_from_slice(BUILTIN_MARK);
        bytes.extend_from_slice(tag.as_bytes());
        bytes
    }

    /// A Runtime and a Prefix holding the given libraries, as (name, contents); gives the
    /// Runtime's `wine` and the Prefix.
    fn runtime_and_prefix(
        dir: &Path,
        runtime: &[(&str, &[u8])],
        prefix: &[(&str, &[u8])],
    ) -> (PathBuf, PathBuf) {
        let wine = dir.join("runtime/bin/wine");
        let dlls = windows_dlls(&wine).unwrap();
        fs::create_dir_all(&dlls).unwrap();
        for (name, bytes) in runtime {
            fs::write(dlls.join(name), bytes).unwrap();
        }
        let prefix_dir = dir.join("prefix");
        let system32 = prefix_system32(&prefix_dir);
        fs::create_dir_all(&system32).unwrap();
        for (name, bytes) in prefix {
            fs::write(system32.join(name), bytes).unwrap();
        }
        (wine, prefix_dir)
    }

    #[test]
    fn the_prefix_gets_the_signed_libraries_in_place_of_copies_made_before_signing() {
        let dir = tempfile::tempdir().unwrap();
        let (signed, unsigned) = (builtin("signed"), builtin("unsigned"));
        let (other, absent) = (builtin("other"), builtin("absent"));
        let (wine, prefix) = runtime_and_prefix(
            dir.path(),
            &[
                ("crypt32.dll", &signed),
                ("other.dll", &other),
                ("absent.dll", &absent),
                ("readme.txt", b"not a library"),
            ],
            &[("CRYPT32.dll", &unsigned), ("other.dll", &other)],
        );
        assert!(!prefix_current(&wine, &prefix));

        assert_eq!(refresh_prefix(&wine, &prefix).unwrap(), 1);

        let system32 = prefix_system32(&prefix);
        assert_eq!(fs::read(system32.join("CRYPT32.dll")).unwrap(), signed);
        assert_eq!(fs::read(system32.join("other.dll")).unwrap(), other);
        assert!(prefix_current(&wine, &prefix));
        let mut names: Vec<_> = fs::read_dir(&system32)
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        assert_eq!(names, ["CRYPT32.dll", "other.dll"]);
        assert_eq!(refresh_prefix(&wine, &prefix).unwrap(), 0);
    }

    #[test]
    fn a_library_that_is_not_wines_own_is_left_alone() {
        let dir = tempfile::tempdir().unwrap();
        let native = b"MZ a native library someone installed".to_vec();
        let (wine, prefix) = runtime_and_prefix(
            dir.path(),
            &[("crypt32.dll", &builtin("signed"))],
            &[("crypt32.dll", &native)],
        );
        assert_eq!(refresh_prefix(&wine, &prefix).unwrap(), 0);
        let copy = prefix_system32(&prefix).join("crypt32.dll");
        assert_eq!(fs::read(copy).unwrap(), native);
        assert!(!prefix_current(&wine, &prefix));
    }

    #[test]
    fn a_prefix_without_the_library_is_not_current() {
        let dir = tempfile::tempdir().unwrap();
        let (wine, prefix) =
            runtime_and_prefix(dir.path(), &[("crypt32.dll", &builtin("signed"))], &[]);
        assert!(!prefix_current(&wine, &prefix));
        assert!(!prefix_current(Path::new("wine"), &prefix));
    }

    #[test]
    fn the_stored_fingerprint_is_read_back_without_blanks() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(stored_thumbprint(dir.path()), None);
        let certs = cert_dir(dir.path());
        fs::create_dir_all(&certs).unwrap();
        fs::write(certs.join("thumbprint"), "ABCD1234\n").unwrap();
        assert_eq!(stored_thumbprint(dir.path()).as_deref(), Some("ABCD1234"));
    }

    /// Two certificates with their keys, as the text of `cert.pem` and `key.pem`, made once for all
    /// the tests: a key takes a while to make.
    fn made(which: usize) -> &'static (String, String) {
        static MADE: OnceLock<Vec<(String, String)>> = OnceLock::new();
        &MADE.get_or_init(|| {
            (0..2)
                .map(|_| {
                    let dir = tempfile::tempdir().unwrap();
                    ensure_cert(dir.path()).unwrap();
                    let certs = cert_dir(dir.path());
                    (
                        fs::read_to_string(certs.join("cert.pem")).unwrap(),
                        fs::read_to_string(certs.join("key.pem")).unwrap(),
                    )
                })
                .collect()
        })[which]
    }

    /// The certificate `which` of [`made`], kept in the data directory `data`.
    fn cert_in(data: &Path, which: usize) -> Cert {
        let (pem, key) = made(which);
        let certs = cert_dir(data);
        fs::create_dir_all(&certs).unwrap();
        fs::write(certs.join("cert.pem"), pem).unwrap();
        fs::write(certs.join("key.pem"), key).unwrap();
        ensure_cert(data).unwrap()
    }

    /// A small PE image as a linker writes one: a DOS header with Wine's mark after it, the PE
    /// headers of `magic` (PE32 or PE32+) with 16 data directories, one section, and `tail` bytes
    /// after the section, where Wine's libraries keep their symbols, so that its length need not
    /// be a multiple of 8.
    fn pe_image(magic: u16, tail: usize) -> Vec<u8> {
        let mut image = vec![0u8; 0x200];
        image[..2].copy_from_slice(b"MZ");
        image[0x3c..0x40].copy_from_slice(&0x80u32.to_le_bytes());
        image[0x40..0x40 + BUILTIN_MARK.len()].copy_from_slice(BUILTIN_MARK);
        let pe = 0x80;
        image[pe..pe + 4].copy_from_slice(b"PE\0\0");
        image[pe + 4..pe + 6].copy_from_slice(&0x8664u16.to_le_bytes());
        image[pe + 6..pe + 8].copy_from_slice(&1u16.to_le_bytes());
        let (optional_len, count) = if magic == 0x20b {
            (240u16, 108)
        } else {
            (224u16, 92)
        };
        image[pe + 20..pe + 22].copy_from_slice(&optional_len.to_le_bytes());
        let optional = pe + 24;
        image[optional..optional + 2].copy_from_slice(&magic.to_le_bytes());
        image[optional + count..optional + count + 4].copy_from_slice(&16u32.to_le_bytes());
        let section = optional + usize::from(optional_len);
        image[section..section + 5].copy_from_slice(b".text");
        image[section + 16..section + 20].copy_from_slice(&0x200u32.to_le_bytes());
        image[section + 20..section + 24].copy_from_slice(&0x200u32.to_le_bytes());
        image.extend((0..0x200 + tail).map(|i| (i * 7 % 251) as u8));
        image
    }

    /// The PE checksum computed apart from the code under test, as the format describes it: the
    /// image's 16-bit words but the checksum's own two, summed, the carries folded in at the end,
    /// plus the image's length.
    fn checksum_of(image: &[u8], at: usize) -> u32 {
        let mut sum: u64 = image
            .chunks(2)
            .enumerate()
            .filter(|(i, _)| i * 2 != at && i * 2 != at + 2)
            .map(|(_, w)| u64::from(w[0]) | (u64::from(w.get(1).copied().unwrap_or(0)) << 8))
            .sum();
        while sum > 0xffff {
            sum = (sum & 0xffff) + (sum >> 16);
        }
        u32::try_from(sum + image.len() as u64).unwrap()
    }

    fn bytes(hex: &str) -> Vec<u8> {
        (0..hex.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
            .collect()
    }

    #[test]
    fn a_signed_image_ends_with_its_signature_where_wine_looks_for_it() {
        let dir = tempfile::tempdir().unwrap();
        let cert = cert_in(dir.path(), 0);
        let image = pe_image(0x20b, 5);
        assert_ne!(image.len() % 8, 0);

        let signed = sign_image(image.clone(), &cert, SystemTime::now()).unwrap();

        assert_eq!(verify_image(&signed, &cert.certificate), Ok(()));
        let layout = PeLayout::of(&signed).unwrap();
        let (offset, size) = layout.table(&signed).unwrap().unwrap();
        // The image, zeros to a multiple of 8 bytes, then the certificate table, which ends the
        // file and is a multiple of 8 bytes long itself.
        assert_eq!(offset, image.len().next_multiple_of(8));
        assert!(signed[image.len()..offset].iter().all(|&b| b == 0));
        assert_eq!(offset + size, signed.len());
        assert_eq!(size % 8, 0);
        assert_eq!(u32_at(&signed, offset), Some(u32::try_from(size).unwrap()));
        assert_eq!(u16_at(&signed, offset + 4), Some(0x0200));
        assert_eq!(u16_at(&signed, offset + 6), Some(0x0002));
        let pkcs7 = without_padding(&signed[offset + 8..]).unwrap();
        assert!(offset + 8 + pkcs7.len() > signed.len() - 8);
        // Nothing else of the image changed but its checksum and its security directory, and the
        // checksum is the image's.
        let fields = [
            layout.checksum..layout.checksum + 4,
            layout.security..layout.security + 8,
        ];
        for (at, (before, after)) in image.iter().zip(&signed).enumerate() {
            if !fields.iter().any(|f| f.contains(&at)) {
                assert_eq!(before, after, "byte {at}");
            }
        }
        assert_eq!(
            u32_at(&signed, layout.checksum),
            Some(checksum_of(&signed, layout.checksum))
        );
    }

    #[test]
    fn a_pe32_image_is_signed_as_well() {
        let dir = tempfile::tempdir().unwrap();
        let cert = cert_in(dir.path(), 0);
        let signed = sign_image(pe_image(0x10b, 1), &cert, SystemTime::now()).unwrap();
        assert_eq!(verify_image(&signed, &cert.certificate), Ok(()));
        let layout = PeLayout::of(&signed).unwrap();
        assert_eq!(layout.security, 0x80 + 24 + 96 + 4 * 8);
        assert_eq!(layout.checksum, 0x80 + 24 + 64);
    }

    #[test]
    fn a_change_after_signing_is_found_but_not_one_to_the_checksum() {
        let dir = tempfile::tempdir().unwrap();
        let cert = cert_in(dir.path(), 0);
        let image = pe_image(0x20b, 3);
        let signed = sign_image(image.clone(), &cert, SystemTime::now()).unwrap();
        let layout = PeLayout::of(&signed).unwrap();
        let (offset, _) = layout.table(&signed).unwrap().unwrap();
        let changed = |at: usize| {
            let mut changed = signed.clone();
            changed[at] ^= 1;
            verify_image(&changed, &cert.certificate)
        };
        // A byte of the section, one of the headers, and one of the padding before the table.
        assert_eq!(changed(0x210), Err("it changed after it was signed"));
        assert_eq!(changed(0x90), Err("it changed after it was signed"));
        assert_eq!(changed(image.len()), Err("it changed after it was signed"));
        // The checksum is no part of what is signed, as Authenticode has it.
        assert_eq!(changed(layout.checksum), Ok(()));
        // The last byte of the signature itself.
        let pkcs7 = without_padding(&signed[offset + 8..]).unwrap();
        assert_eq!(
            changed(offset + 8 + pkcs7.len() - 1),
            Err("its signature does not verify")
        );
        // A byte of the padding after the signature is not a zero any more.
        if offset + 8 + pkcs7.len() < signed.len() {
            assert_eq!(changed(signed.len() - 1), Err(NOT_AUTHENTICODE));
        }
        // An unsigned image.
        assert_eq!(
            verify_image(&image, &cert.certificate),
            Err("it is not signed")
        );
    }

    /// `cert` again with a serial number of `len` bytes, signed anew with its key: each byte less
    /// makes a signature two bytes shorter, as the serial number is in it twice.
    fn with_serial(cert: &Cert, len: usize) -> Cert {
        let mut certificate = cert.certificate.clone();
        let serial: Vec<u8> = (0..len).map(|i| 0x41 + i as u8).collect();
        certificate.tbs_certificate.serial_number = SerialNumber::new(&serial).unwrap();
        let key = RsaPrivateKey::from_pkcs8_pem(&made(0).1).unwrap();
        let signer = SigningKey::<Sha256>::new(key);
        let tbs = certificate.tbs_certificate.to_der().unwrap();
        let signature = signer.try_sign(&tbs).unwrap().to_vec();
        certificate.signature = BitString::from_bytes(&signature).unwrap();
        Cert {
            pem: cert.pem.clone(),
            der: cert.der.clone(),
            thumbprint: String::new(),
            certificate,
            signer,
        }
    }

    #[test]
    fn a_signature_of_any_length_is_padded_to_a_multiple_of_8_bytes() {
        let dir = tempfile::tempdir().unwrap();
        let cert = cert_in(dir.path(), 0);
        let mut paddings = std::collections::BTreeSet::new();
        for len in 1..=8 {
            let cert = with_serial(&cert, len);
            let signed = sign_image(pe_image(0x20b, 0), &cert, SystemTime::now()).unwrap();
            assert_eq!(verify_image(&signed, &cert.certificate), Ok(()), "{len}");
            let layout = PeLayout::of(&signed).unwrap();
            let (offset, size) = layout.table(&signed).unwrap().unwrap();
            assert_eq!(size % 8, 0);
            assert_eq!(u32_at(&signed, offset), Some(u32::try_from(size).unwrap()));
            let pkcs7 = without_padding(&signed[offset + 8..]).unwrap();
            paddings.insert(size - 8 - pkcs7.len());
        }
        // A serial number changes a signature's length by two bytes a byte: four paddings.
        assert_eq!(paddings.len(), 4, "{paddings:?}");
    }

    #[test]
    fn an_image_digest_changed_inside_the_signature_is_found() {
        // The image changed, and its new digest written into the signature's content, which the
        // message digest among the signed attributes then does not match.
        let dir = tempfile::tempdir().unwrap();
        let cert = cert_in(dir.path(), 0);
        let signed = sign_image(pe_image(0x20b, 0), &cert, SystemTime::now()).unwrap();
        let layout = PeLayout::of(&signed).unwrap();
        let (offset, _) = layout.table(&signed).unwrap().unwrap();
        let mut forged = signed.clone();
        forged[0x210] ^= 1;
        let (old, new) = (
            layout.digest(&signed, offset),
            layout.digest(&forged, offset),
        );
        let at = forged
            .windows(32)
            .position(|w| w == old.as_slice())
            .unwrap();
        forged[at..at + 32].copy_from_slice(&new);
        assert_eq!(
            verify_image(&forged, &cert.certificate),
            Err("its signed content is not what it signed")
        );
    }

    #[test]
    fn signing_again_replaces_the_signature() {
        let dir = tempfile::tempdir().unwrap();
        let first = cert_in(&dir.path().join("first"), 0);
        let second = cert_in(&dir.path().join("second"), 1);
        let once = sign_image(pe_image(0x20b, 5), &first, SystemTime::now()).unwrap();

        let again = sign_image(once.clone(), &second, SystemTime::now()).unwrap();

        assert_eq!(verify_image(&again, &second.certificate), Ok(()));
        let other = Err("it is signed with another certificate");
        assert_eq!(verify_image(&again, &first.certificate), other);
        assert_eq!(verify_image(&once, &second.certificate), other);
        // One certificate table, where the first one was.
        let layout = PeLayout::of(&again).unwrap();
        let (first_offset, _) = layout.table(&once).unwrap().unwrap();
        let (offset, size) = layout.table(&again).unwrap().unwrap();
        assert_eq!(offset, first_offset);
        assert_eq!(offset + size, again.len());
        let thrice = sign_image(again.clone(), &second, SystemTime::now()).unwrap();
        assert_eq!(thrice.len(), again.len());
        assert_eq!(verify_image(&thrice, &second.certificate), Ok(()));
    }

    #[test]
    fn what_is_not_a_pe_image_with_a_security_directory_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let cert = cert_in(dir.path(), 0);
        let sign = |image: Vec<u8>| sign_image(image, &cert, SystemTime::now()).unwrap_err();
        let image = pe_image(0x20b, 0);
        let edited = |at: usize, value: &[u8]| {
            let mut edited = image.clone();
            edited[at..at + value.len()].copy_from_slice(value);
            edited
        };
        let not_pe = "it is not a PE image";
        assert_eq!(sign(b"not a library".to_vec()), not_pe);
        assert_eq!(sign(image[..0x99].to_vec()), not_pe);
        assert_eq!(sign(edited(0x3c, &u32::MAX.to_le_bytes())), not_pe);
        assert_eq!(sign(edited(0x80, b"NE")), not_pe);
        assert_eq!(sign(edited(0x98, &0x107u16.to_le_bytes())), not_pe);
        let none = "it has no security directory";
        assert_eq!(sign(image[..0x9a].to_vec()), none);
        assert_eq!(sign(edited(0x98 + 108, &4u32.to_le_bytes())), none);
        assert_eq!(sign(edited(0x80 + 20, &128u16.to_le_bytes())), none);
        // A certificate table that does not end the file, where Wine would not look for it.
        let table = |offset: u32, size: u32| {
            let mut entry = offset.to_le_bytes().to_vec();
            entry.extend_from_slice(&size.to_le_bytes());
            edited(0x98 + 112 + 32, &entry)
        };
        let elsewhere = "its signature is not at the end of the file";
        assert_eq!(sign(table(0x200, 0x100)), elsewhere);
        assert_eq!(sign(table(0x100, 0x300)), elsewhere);
        assert_eq!(sign(table(0x98, 0x368)), elsewhere);
    }

    #[test]
    fn a_signature_is_read_to_its_own_end_when_only_zeros_follow() {
        let der = OctetString::new(vec![1, 2, 3]).unwrap().to_der().unwrap();
        assert_eq!(without_padding(&der), Some(der.as_slice()));
        let padded = [der.clone(), vec![0; 5]].concat();
        assert_eq!(without_padding(&padded), Some(der.as_slice()));
        assert_eq!(without_padding(&[der.clone(), vec![0, 1]].concat()), None);
        assert_eq!(without_padding(&der[..3]), None);
        assert_eq!(without_padding(&[]), None);
    }

    #[test]
    fn the_certificate_is_made_once_as_openssl_made_it_and_kept() {
        let dir = tempfile::tempdir().unwrap();
        let cert = ensure_cert(dir.path()).unwrap();
        let certs = cert_dir(dir.path());
        let der = fs::read(certs.join("cert.der")).unwrap();
        assert_eq!(cert.thumbprint, upper_hex(&Sha1::digest(&der)));
        assert_eq!(cert.thumbprint.len(), 40);
        assert_eq!(stored_thumbprint(dir.path()), Some(cert.thumbprint.clone()));
        assert_eq!(certificate_of(&cert.pem).to_der().unwrap(), der);
        let mode = fs::metadata(certs.join("key.pem"))
            .unwrap()
            .permissions()
            .mode();
        assert_eq!(mode & 0o777, 0o600);
        let debug = format!("{cert:?}");
        assert!(debug.contains(&cert.thumbprint) && !debug.contains("signer"));

        let tbs = &cert.certificate.tbs_certificate;
        let name = bytes(concat!(
            "3049310b3009060355040613025553",
            "311e301c060355040a0c154d6963726f736f667420436f72706f726174696f6e",
            "311a301806035504030c114d6963726f736f66742057696e646f7773",
        ));
        assert_eq!(tbs.subject.to_der().unwrap(), name);
        assert_eq!(tbs.issuer, tbs.subject);
        assert_eq!(tbs.version, Version::V3);
        let serial = tbs.serial_number.as_bytes();
        assert_eq!(serial.len(), SERIAL_LEN);
        assert!((0x40..0x80).contains(&serial[0]));
        let lasts =
            tbs.validity.not_after.to_unix_duration() - tbs.validity.not_before.to_unix_duration();
        assert_eq!(lasts, Duration::from_secs(7300 * 24 * 60 * 60));
        assert!(matches!(tbs.validity.not_before, Time::UtcTime(_)));
        let key_id = Sha1::digest(tbs.subject_public_key_info.subject_public_key.raw_bytes());
        let extensions: Vec<_> = tbs
            .extensions
            .as_ref()
            .unwrap()
            .iter()
            .map(|e| (e.extn_id, e.critical, e.extn_value.as_bytes().to_vec()))
            .collect();
        assert_eq!(
            extensions,
            [
                (
                    oid::SUBJECT_KEY_IDENTIFIER,
                    false,
                    [bytes("0414"), key_id.to_vec()].concat()
                ),
                (
                    oid::AUTHORITY_KEY_IDENTIFIER,
                    false,
                    [bytes("30168014"), key_id.to_vec()].concat()
                ),
                (oid::BASIC_CONSTRAINTS, true, bytes("30030101ff")),
                (
                    oid::EXTENDED_KEY_USAGE,
                    false,
                    bytes("300a06082b06010505070303")
                ),
            ]
        );
        // Self-signed, with SHA-256 and an RSA key of 2048 bits.
        assert_eq!(
            cert.certificate.signature_algorithm.oid,
            oid::SHA256_WITH_RSA_ENCRYPTION
        );
        let public =
            RsaPublicKey::from_public_key_der(&tbs.subject_public_key_info.to_der().unwrap())
                .unwrap();
        assert_eq!(rsa::traits::PublicKeyParts::size(&public), KEY_BITS / 8);
        let signature = Signature::try_from(cert.certificate.signature.raw_bytes()).unwrap();
        VerifyingKey::<Sha256>::new(public)
            .verify(&tbs.to_der().unwrap(), &signature)
            .unwrap();

        // Kept: made again, it is the same, and its files are untouched.
        let files = ["cert.pem", "key.pem", "cert.der", "thumbprint"]
            .map(|f| fs::read(certs.join(f)).unwrap());
        let again = ensure_cert(dir.path()).unwrap();
        assert_eq!(again.thumbprint, cert.thumbprint);
        assert_eq!(
            ["cert.pem", "key.pem", "cert.der", "thumbprint"]
                .map(|f| fs::read(certs.join(f)).unwrap()),
            files
        );
        let mut names: Vec<_> = fs::read_dir(&certs)
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        assert_eq!(names, ["cert.der", "cert.pem", "key.pem", "thumbprint"]);
    }

    fn certificate_of(pem: &Path) -> Certificate {
        Certificate::from_pem(fs::read(pem).unwrap()).unwrap()
    }

    #[test]
    fn a_certificate_whose_key_is_not_beside_it_is_made_again() {
        let dir = tempfile::tempdir().unwrap();
        let kept = cert_in(dir.path(), 0);
        let certs = cert_dir(dir.path());
        // Another certificate's key.
        fs::write(certs.join("key.pem"), &made(1).1).unwrap();
        let remade = ensure_cert(dir.path()).unwrap();
        assert_ne!(remade.thumbprint, kept.thumbprint);
        assert_ne!(
            remade.thumbprint,
            cert_in(&dir.path().join("other"), 1).thumbprint
        );
        assert_eq!(
            stored_thumbprint(dir.path()),
            Some(remade.thumbprint.clone())
        );
        assert_eq!(
            fs::read(certs.join("cert.der")).unwrap(),
            certificate_of(&remade.pem).to_der().unwrap()
        );
        // A certificate that cannot be read.
        fs::write(certs.join("cert.pem"), "not a certificate").unwrap();
        let again = ensure_cert(dir.path()).unwrap();
        assert_ne!(again.thumbprint, remade.thumbprint);
        assert_eq!(
            ensure_cert(dir.path()).unwrap().thumbprint,
            again.thumbprint
        );
    }

    #[test]
    fn a_key_older_openssl_wrote_is_read() {
        let dir = tempfile::tempdir().unwrap();
        let kept = cert_in(dir.path(), 0);
        let key_file = cert_dir(dir.path()).join("key.pem");
        let key = RsaPrivateKey::from_pkcs8_pem(&fs::read_to_string(&key_file).unwrap()).unwrap();
        let pkcs1 = key.to_pkcs1_pem(LineEnding::LF).unwrap();
        assert!(pkcs1.starts_with("-----BEGIN RSA PRIVATE KEY-----"));
        fs::write(&key_file, pkcs1.as_bytes()).unwrap();
        assert_eq!(ensure_cert(dir.path()).unwrap().thumbprint, kept.thumbprint);
    }

    #[test]
    fn the_fixed_parts_of_a_signature_are_those_osslsigncode_writes() {
        // As osslsigncode 2.8 wrote them for `-n "Microsoft Windows"`.
        assert_eq!(
            opus_info(SIGN_NAME).unwrap().to_der().unwrap(),
            bytes("3015a01381114d6963726f736f66742057696e646f7773")
        );
        assert_eq!(
            Any::encode_from(&vec![oid::INDIVIDUAL_CODE_SIGNING])
                .unwrap()
                .to_der()
                .unwrap(),
            bytes("300c060a2b060104018237020115")
        );
        assert_eq!(Any::from_der(&PE_IMAGE_DATA).unwrap().tag(), Tag::Sequence);
        let link: Vec<u16> = PE_IMAGE_DATA[12..]
            .chunks(2)
            .map(|c| u16::from_be_bytes([c[0], c[1]]))
            .collect();
        assert_eq!(String::from_utf16(&link).unwrap(), "<<<Obsolete>>>");
    }

    #[test]
    fn the_runtime_is_signed_library_by_library_and_told_signed_by_one() {
        let dir = tempfile::tempdir().unwrap();
        let cert = cert_in(&dir.path().join("data"), 0);
        let (crypt32, other) = (pe_image(0x20b, 3), pe_image(0x20b, 0));
        let (wine, _) = runtime_and_prefix(
            dir.path(),
            &[
                ("crypt32.dll", &crypt32),
                ("other.DLL", &other),
                ("readme.txt", b"not a library"),
            ],
            &[],
        );
        assert!(!runtime_signed(&wine, &cert.pem));

        assert_eq!(sign_runtime(&wine, &cert).unwrap(), 2);

        assert!(runtime_signed(&wine, &cert.pem));
        let dlls = windows_dlls(&wine).unwrap();
        for name in ["crypt32.dll", "other.DLL"] {
            let image = fs::read(dlls.join(name)).unwrap();
            assert_eq!(verify_image(&image, &cert.certificate), Ok(()), "{name}");
        }
        assert_eq!(fs::read(dlls.join("readme.txt")).unwrap(), b"not a library");
        let mut names: Vec<_> = fs::read_dir(&dlls)
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        assert_eq!(names, ["crypt32.dll", "other.DLL", "readme.txt"]);
        // Not by another certificate, nor by one that is not there.
        let another = cert_in(&dir.path().join("another"), 1);
        assert!(!runtime_signed(&wine, &another.pem));
        assert!(!runtime_signed(&wine, &dir.path().join("absent.pem")));
        assert!(!runtime_signed(Path::new("wine"), &cert.pem));
        // A library changed after it was signed is not.
        let mut changed = fs::read(dlls.join("crypt32.dll")).unwrap();
        changed[0x300] ^= 1;
        fs::write(dlls.join("crypt32.dll"), changed).unwrap();
        assert!(!runtime_signed(&wine, &cert.pem));
    }

    /// One library tells whether all are signed, so a run that stops early must not have put that
    /// one in place already: the next run would take the work for done. Here a folder is in the way
    /// of the draft of the library the Runtime's folder lists right after it.
    #[test]
    fn a_run_cut_short_is_told_from_a_finished_one_and_the_next_does_the_rest() {
        let dir = tempfile::tempdir().unwrap();
        let cert = cert_in(&dir.path().join("data"), 0);
        let image = pe_image(0x20b, 0);
        // Made between the others: some file systems list the file made last first, or last.
        let names: Vec<String> = (0..6)
            .map(|n| format!("before{n}.dll"))
            .chain([SENTINEL.to_owned()])
            .chain((0..6).map(|n| format!("after{n}.dll")))
            .collect();
        let files: Vec<(&str, &[u8])> = names.iter().map(|n| (n.as_str(), &image[..])).collect();
        let (wine, prefix) = runtime_and_prefix(dir.path(), &files, &files);
        let (dlls, system32) = (windows_dlls(&wine).unwrap(), prefix_system32(&prefix));
        let listed_after_it = || {
            let mut listed = fs::read_dir(&dlls).unwrap().map(|e| e.unwrap().path());
            let _ = listed.find(|path| is_sentinel(path));
            listed.next().unwrap_or_else(|| dlls.join(&names[0]))
        };

        let in_the_way = draft_of(&listed_after_it());
        fs::create_dir(&in_the_way).unwrap();
        assert!(sign_runtime(&wine, &cert).is_err());
        assert!(!runtime_signed(&wine, &cert.pem));
        fs::remove_dir(&in_the_way).unwrap();
        assert_eq!(sign_runtime(&wine, &cert).unwrap(), names.len());
        assert!(runtime_signed(&wine, &cert.pem));
        for name in &names {
            let signed = fs::read(dlls.join(name)).unwrap();
            assert_eq!(verify_image(&signed, &cert.certificate), Ok(()), "{name}");
        }

        let in_the_way = draft_of(&system32.join(listed_after_it().file_name().unwrap()));
        fs::create_dir(&in_the_way).unwrap();
        assert!(refresh_prefix(&wine, &prefix).is_err());
        assert!(!prefix_current(&wine, &prefix));
        fs::remove_dir(&in_the_way).unwrap();
        refresh_prefix(&wine, &prefix).unwrap();
        assert!(prefix_current(&wine, &prefix));
        for name in &names {
            let (theirs, ours) = (dlls.join(name), system32.join(name));
            assert!(same_contents(&theirs, &ours), "{name}");
        }
        // Also where the folder lists none after it.
        let last = libraries(&wine).unwrap().pop().unwrap();
        assert!(is_sentinel(&last), "{}", last.display());
    }

    #[test]
    fn a_library_that_cannot_be_signed_fails_the_step_by_its_name_alone() {
        let dir = tempfile::tempdir().unwrap();
        let cert = cert_in(&dir.path().join("data"), 0);
        let (wine, _) = runtime_and_prefix(dir.path(), &[("crypt32.dll", b"MZ but no more")], &[]);
        let failure = sign_runtime(&wine, &cert).unwrap_err();
        assert_eq!(failure.code, codes::PROVISION_LINE_FAILED);
        assert_eq!(failure.reason, "signing crypt32.dll: it is not a PE image");
        let dlls = windows_dlls(&wine).unwrap();
        assert_eq!(
            fs::read(dlls.join("crypt32.dll")).unwrap(),
            b"MZ but no more"
        );
        assert_eq!(fs::read_dir(&dlls).unwrap().count(), 1);
    }
}
