//! Locks a PDF with a password, and says what people can do with it.
//!
//! This is the encryption of PDF 2.0, AES with keys of 256 bits. Programs that only know PDF 1.7 can open it, too, unless
//! they are more than fifteen years old. The numbers of the algorithms are those of ISO 32000-2.

use super::aes::{Aes, Block};
use super::objects::{dict, name};
use crate::data;
use crate::error::{Code, Error, Result};
use lopdf::{Dictionary, Object, Permissions, StringFormat};
use serde::Deserialize;
use sha2::{Digest, Sha256, Sha384, Sha512};

/// Longer passwords would be cut off, and not by every program at the same place.
const LONGEST: usize = 127;
/// Stands before the first block if the key is only used once.
const NOTHING: Block = [0; 16];
/// Bits that have to be set, although they don't mean anything.
const UNUSED_RIGHTS: u32 = 0xFFFF_F0C0;

/// Something that people can do with a PDF, in the way that PDF programs offer these rights.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Permission {
    Print,
    /// Only in low quality.
    PrintDraft,
    Copy,
    /// Everything that follows, and the content of the pages.
    Change,
    /// Comments, and what is in the fields.
    Comment,
    FillIn,
    ArrangePages,
}

impl Permission {
    fn flags(self) -> Permissions {
        match self {
            Permission::Print => Permissions::PRINTABLE | Permissions::PRINTABLE_IN_HIGH_QUALITY,
            Permission::PrintDraft => Permissions::PRINTABLE,
            Permission::Copy => Permissions::COPYABLE,
            Permission::Change => {
                Permissions::MODIFIABLE | Permission::Comment.flags() | Permission::ArrangePages.flags()
            }
            Permission::Comment => Permissions::ANNOTABLE | Permission::FillIn.flags(),
            Permission::FillIn => Permissions::FILLABLE,
            Permission::ArrangePages => Permissions::ASSEMBLABLE,
        }
    }
}

/// What the caller of `render` says about it.
pub struct Wanted {
    pub password: Option<String>,
    pub owner_password: Option<String>,
    pub permissions: Option<Vec<Permission>>,
    /// Bytes that nobody can guess, as base64. The libraries add them.
    pub random: Option<String>,
}

#[derive(Debug, Clone)]
pub struct Lock {
    /// Opens the PDF. It's empty if everybody can do that.
    password: String,
    /// Gives all rights. Without it, nobody can get them.
    owner_password: Option<String>,
    rights: Permissions,
    seed: [u8; 32],
}

impl Lock {
    /// Returns nothing if the PDF is open to everybody.
    pub fn new(wanted: Wanted) -> Result<Option<Lock>> {
        let Wanted { password, owner_password, permissions, random } = wanted;
        if password.is_none() && owner_password.is_none() && permissions.is_none() {
            return Ok(None);
        }
        let wrong = |message: &str| Err(Error::new(Code::InvalidOptions, message));
        for (name, password) in [("password", &password), ("owner password", &owner_password)] {
            password.as_ref().map_or(Ok(()), |password| check(name, password))?;
        }
        if password.is_none() && permissions.is_none() {
            return wrong(
                "An owner password alone protects nothing. Add a password, or permissions that say what others can do.",
            );
        }
        if permissions.is_some() && password.is_some() && password == owner_password {
            return wrong(
                "With the same password for the owner and everybody else, the permissions would have no effect.",
            );
        }
        let Some(seed) = random.and_then(|random| data::base64(&random)?.try_into().ok()) else {
            return wrong("Locking a PDF needs 32 random bytes.");
        };
        let rights = match &permissions {
            None => Permissions::all(),
            // Everybody can have the text read out.
            Some(permissions) => permissions
                .iter()
                .fold(Permissions::COPYABLE_FOR_ACCESSIBILITY, |rights, permission| rights | permission.flags()),
        };
        // Without other rights for anybody, there is no difference between an owner and others.
        let owner_password = owner_password.or_else(|| password.clone().filter(|_| permissions.is_none()));
        Ok(Some(Lock { password: password.unwrap_or_default(), owner_password, rights, seed }))
    }

    /// Makes a new key for a file.
    pub fn key(&self) -> Key {
        let mut random = Random { seed: self.seed, used: 0 };
        let key: [u8; 32] = random.bytes();
        let rights = self.rights.bits() as u32 | UNUSED_RIGHTS;
        let user = Entry::new(&self.password, &[], &key, &mut random);
        let owner = match &self.owner_password {
            Some(password) => Entry::new(password, &user.check, &key, &mut random),
            None => Entry::closed(&mut random),
        };
        // Algorithm 10
        let mut block = [0; 16];
        block[..4].copy_from_slice(&rights.to_le_bytes());
        block[4..12].copy_from_slice(b"\xFF\xFF\xFF\xFFTadb");
        block[12..].copy_from_slice(&random.bytes::<4>());
        let aes = Aes::new(&key);
        aes.encrypt(&NOTHING, &mut block);
        let binary = |bytes: &[u8]| Object::String(bytes.to_vec(), StringFormat::Hexadecimal);
        let filter = dict([
            ("Type", name("CryptFilter")),
            ("CFM", name("AESV3")),
            ("AuthEvent", name("DocOpen")),
            ("Length", 32.into()),
        ]);
        let entries = dict([
            ("Filter", name("Standard")),
            ("V", 5.into()),
            ("R", 6.into()),
            ("Length", 256.into()),
            ("P", i64::from(rights as i32).into()),
            ("U", binary(&user.check)),
            ("UE", binary(&user.key)),
            ("O", binary(&owner.check)),
            ("OE", binary(&owner.key)),
            ("Perms", binary(&block)),
            ("CF", dict([("StdCF", filter.into())]).into()),
            ("StmF", name("StdCF")),
            ("StrF", name("StdCF")),
        ]);
        Key { entries, aes, random }
    }
}

/// What encrypts a file.
pub struct Key {
    /// What programs need to find the key when they have a password.
    pub entries: Dictionary,
    aes: Aes,
    random: Random,
}

impl Key {
    /// Encrypts all texts in an object, and the content of a stream.
    pub fn lock(&mut self, object: &mut Object) {
        match object {
            Object::String(text, format) => {
                *text = self.encrypt(text);
                *format = StringFormat::Hexadecimal;
            }
            Object::Array(items) => items.iter_mut().for_each(|item| self.lock(item)),
            Object::Dictionary(entries) => entries.iter_mut().for_each(|(_, value)| self.lock(value)),
            Object::Stream(stream) => {
                stream.dict.iter_mut().for_each(|(_, value)| self.lock(value));
                let content = self.encrypt(&stream.content);
                stream.set_content(content);
            }
            _ => {}
        }
    }

    /// Algorithm 1.A
    fn encrypt(&mut self, content: &[u8]) -> Vec<u8> {
        let before: Block = self.random.bytes();
        let missing = 16 - content.len() % 16;
        let mut bytes = Vec::with_capacity(16 + content.len() + missing);
        bytes.extend_from_slice(&before);
        bytes.extend_from_slice(content);
        bytes.resize(bytes.len() + missing, missing as u8);
        self.aes.encrypt(&before, &mut bytes[16..]);
        bytes
    }
}

/// What a file says about one of its passwords.
struct Entry {
    /// Shows if a password is the right one.
    check: [u8; 48],
    /// The key of the file, which only the right password can read.
    key: [u8; 32],
}

impl Entry {
    /// Algorithms 8 and 9. `user` is the check of the other password, if this one is for the owner.
    fn new(password: &str, user: &[u8], key: &[u8; 32], random: &mut Random) -> Entry {
        let salts: [u8; 16] = random.bytes();
        let mut check = [0; 48];
        check[..32].copy_from_slice(&hash(password, &salts[..8], user));
        check[32..].copy_from_slice(&salts);
        let mut key = *key;
        Aes::new(&hash(password, &salts[8..], user)).encrypt(&NOTHING, &mut key);
        Entry { check, key }
    }

    /// No password fits.
    fn closed(random: &mut Random) -> Entry {
        Entry { check: random.bytes(), key: random.bytes() }
    }
}

/// Algorithm 2.B, which takes long on purpose, so that nobody can try many passwords.
fn hash(password: &str, salt: &[u8], user: &[u8]) -> [u8; 32] {
    let start = Sha256::new().chain_update(password).chain_update(salt).chain_update(user);
    let mut key = start.finalize().to_vec();
    let mut round = 0;
    loop {
        let mut text = [password.as_bytes(), &key, user].concat().repeat(64);
        let before = key[16..32].try_into().expect("a hash has 32 bytes or more");
        Aes::new(&key[..16]).encrypt(before, &mut text);
        key = match text[..16].iter().map(|byte| u32::from(*byte)).sum::<u32>() % 3 {
            0 => Sha256::digest(&text).to_vec(),
            1 => Sha384::digest(&text).to_vec(),
            _ => Sha512::digest(&text).to_vec(),
        };
        round += 1;
        if round >= 64 && text.last().is_some_and(|byte| i32::from(*byte) <= round - 32) {
            return key[..32].try_into().expect("a hash has 32 bytes or more");
        }
    }
}

/// Makes numbers that nobody can guess out of a few that the caller has passed, because the engine has no source of its
/// own.
struct Random {
    seed: [u8; 32],
    used: u64,
}

impl Random {
    fn bytes<const N: usize>(&mut self) -> [u8; N] {
        let mut bytes = [0; N];
        for chunk in bytes.chunks_mut(32) {
            let numbers = Sha256::new().chain_update(self.seed).chain_update(self.used.to_be_bytes()).finalize();
            chunk.copy_from_slice(&numbers[..chunk.len()]);
            self.used += 1;
        }
        bytes
    }
}

/// What a password can have. The standard says that programs prepare passwords in a way that turns some characters into
/// others, but most programs don't. These are characters that stay the same, so they work everywhere.
const LETTERS: [std::ops::RangeInclusive<char>; 21] = [
    ' '..='~',
    '¡'..='§',
    '©'..='©',
    '«'..='¬',
    '®'..='®',
    '°'..='±',
    '¶'..='·',
    '»'..='»',
    '¿'..='ı',
    'Ĵ'..='ľ',
    'Ł'..='ň',
    'Ŋ'..='ž',
    'Ά'..='Ά',
    'Έ'..='Ί',
    'Ό'..='Ό',
    'Ύ'..='Ρ',
    'Σ'..='ώ',
    'Ѐ'..='ҁ',
    'Ҋ'..='ӎ',
    'Ӑ'..='ӵ',
    '€'..='€',
];

fn check(name: &str, password: &str) -> Result<()> {
    let problem = if password.is_empty() {
        format!("The {name} is empty.")
    } else if let Some(letter) = password.chars().find(|c| !LETTERS.iter().any(|range| range.contains(c))) {
        format!(
            "The {name} has a character that doesn't work in every PDF program: \"{}\". Latin, Greek and Cyrillic letters, \
             digits and the usual signs do.",
            letter.escape_debug()
        )
    } else if password.len() > LONGEST {
        format!(
            "The {name} is too long. It can have {LONGEST} letters at most, or half as many if they aren't from A to Z."
        )
    } else {
        return Ok(());
    };
    Err(Error::new(Code::InvalidOptions, problem))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn passwords_work_in_every_program() {
        for letter in LETTERS.into_iter().flatten() {
            let text = letter.to_string();
            assert_eq!(stringprep::saslprep(&text).unwrap(), text, "{letter} {:X}", letter as u32);
        }
    }
}
