/^static struct sipkey generate_hash_secret_salt(void);/d
/^static struct sipkey$/ {
N
/\ngenerate_hash_secret_salt(void) {/ {
:skip
N
/\n}$/d
b skip
}
}
s/parser->m_hash_secret_salt_128 = generate_hash_secret_salt();/return XML_FALSE;/
/^getDebugLevel(const char \*variableName, unsigned long defaultDebugLevel) {/,/^}/c\
getDebugLevel(const char *variableName, unsigned long defaultDebugLevel) { return defaultDebugLevel; }
