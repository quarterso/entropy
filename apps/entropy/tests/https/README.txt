For tests/fetch_https.rs only. Nothing here protects anything, and nothing here is in a program that ships.

authority.pem        signed the three certificates below; its own key was deleted after that
other-authority.pem  signed nothing
good.der             for 127.0.0.1 and localhost, 2020 to 2120
wrong-name.der       for elsewhere.example, 2020 to 2120
expired.der          for 127.0.0.1 and localhost, 2020 to 1 January 2021
server-key.der       the key of the test server, the same for the three

Made on 25 December 2026 with openssl req, openssl genpkey and openssl x509, ECDSA P-256. Checked with python3's ssl module: good is
accepted with authority.pem and refused with other-authority.pem, and the two bad ones are refused for their name and their date.
