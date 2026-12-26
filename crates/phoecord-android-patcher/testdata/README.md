# Test keystores

Made for the tests of this crate with `keytool` of JDK 25 and used nowhere else: no PhoeCord
build and no user's copy is signed with them. The password is the one every keystore of the
patcher has (`src/key.rs`), the alias is `phoecord`, the keys are RSA 2048.

| File | Made with | As |
|:--|:--|:--|
| `keytool-pkcs12.jks` | nothing added | JDK 16 and later: PKCS#12, AES-256 |
| `keytool-pkcs12-old.jks` | `-J-Dkeystore.pkcs12.legacy` | JDK 9 to 15: PKCS#12, 3DES and RC2 |
| `keytool-java8.jks` | `-storetype JKS` | JDK 8: Sun's own format |

The SHA-256 of each certificate, as `keytool -list -v` prints it, is in `src/tests.rs`.
