static char *xml_copy(const char *text, size_t length) {
    char *result = hl_alloc(length + 1);
    if (!result) return NULL;
    memcpy(result, text, length);
    result[length] = 0;
    return result;
}

static char *xml_dup(const char *text) { return xml_copy(text, strlen(text)); }

typedef struct XmlEvent {
    struct XmlEvent *next;
    size_t count;
    char *fields[];
} XmlEvent;

typedef struct XmlReader {
    XML_Parser parser;
    XmlEvent *first, *last;
    const char *error;
    bool failed;
} XmlReader;

static void stop(XmlReader *reader, const char *reason) {
    reader->error = reason;
    XML_StopParser(reader->parser, XML_FALSE);
}

static XmlEvent *event(XmlReader *r, const char *kind, const char *text, int len, size_t count) {
    if (r->error) return NULL;
    XmlEvent *e = calloc(1, sizeof *e + (count + 2) * sizeof(char *));
    if (!e) { stop(r, "out of memory"); return NULL; }
    e->count = count + 2;
    e->fields[0] = xml_dup(kind);
    e->fields[1] = len < 0 ? xml_dup(text) : xml_copy(text, len);
    if (r->last) r->last->next = e;
    else r->first = e;
    r->last = e;
    if (!e->fields[0] || !e->fields[1]) { stop(r, "out of memory"); return NULL; }
    return e;
}

static void start(void *raw, const char *name, const char **attrs) {
    size_t n = 0;
    while (attrs[n]) n++;
    XmlEvent *e = event(raw, "start", name, -1, n);
    if (!e) return;
    for (size_t i = 0; i < n; i++) {
        e->fields[2+i] = xml_dup(attrs[i]);
        if (!e->fields[2+i]) { stop(raw, "out of memory"); return; }
    }
}

static void end(void *raw, const char *name) { event(raw, "end", name, -1, 0); }
static void chars(void *raw, const char *s, int n) { event(raw, "text", s, n, 0); }
static void namespace_start(void *raw, const char *prefix, const char *uri) {
    XmlEvent *e = event(raw, "namespace", prefix ? prefix : "", -1, 1);
    if (e && !(e->fields[2] = xml_dup(uri ? uri : ""))) stop(raw, "out of memory");
}
static void doctype(void *raw, const char *name, const char *system, const char *public_id, int internal) {
    stop(raw, "document types disabled");
}

XmlHandle hl_xml_new(void) {
    uint8_t salt[16];
    if (hl_disk_random((char *)salt, sizeof salt) != sizeof salt) return NULL;
    XmlReader *r = calloc(1, sizeof *r);
    if (!r) return NULL;
    r->parser = XML_ParserCreateNS(NULL, 31);
    if (!r->parser) { free(r); return NULL; }
    if (!XML_SetHashSalt16Bytes(r->parser, salt)) {
        XML_ParserFree(r->parser);
        free(r);
        return NULL;
    }
    XML_SetUserData(r->parser, r);
    XML_SetReturnNSTriplet(r->parser, 1);
    XML_SetNamespaceDeclHandler(r->parser, namespace_start, NULL);
    XML_SetElementHandler(r->parser, start, end);
    XML_SetStartDoctypeDeclHandler(r->parser, doctype);
    XML_SetCharacterDataHandler(r->parser, chars);
    return r;
}

bool hl_xml_next(XmlHandle raw) {
    XmlReader *r = raw;
    XmlEvent *e = r->first;
    if (!e) return false;
    r->first = e->next;
    if (!r->first) r->last = NULL;
    for (size_t i = 0; i < e->count; i++) free(e->fields[i]);
    free(e);
    return r->first != NULL;
}

void hl_xml_free(XmlHandle raw) {
    XmlReader *r = raw;
    while (hl_xml_next(r)) {}
    XML_ParserFree(r->parser);
    free(r);
}

bool hl_xml_feed(XmlHandle raw, const uint8_t *data, size_t count, bool final) {
    XmlReader *r = raw;
    if (count > INT_MAX) { r->error = "chunk too large"; return false; }
    if (r->error || r->failed) return false;
    r->failed = XML_Parse(r->parser, count ? (const char *)data : "", (int)count, final) != XML_STATUS_OK;
    return !r->failed;
}

int64_t hl_xml_line(XmlHandle raw) { return XML_GetCurrentLineNumber(((XmlReader *)raw)->parser); }
int64_t hl_xml_column(XmlHandle raw) { return XML_GetCurrentColumnNumber(((XmlReader *)raw)->parser); }

const char *hl_xml_error(XmlHandle raw) {
    XmlReader *r = raw;
    return r->error ? r->error : XML_ErrorString(XML_GetErrorCode(r->parser));
}

const char *hl_xml_field(XmlHandle raw, int64_t index) {
    XmlEvent *e = ((XmlReader *)raw)->first;
    return e && index >= 0 && (size_t)index < e->count ? e->fields[index] : NULL;
}
