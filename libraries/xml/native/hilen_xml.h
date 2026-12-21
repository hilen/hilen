#ifndef HILEN_XML_H
#define HILEN_XML_H
#include <stddef.h>
#include <stdint.h>
typedef void *XmlHandle;
XmlHandle hl_xml_new(void);
void hl_xml_free(XmlHandle raw);
bool hl_xml_feed(XmlHandle raw, const uint8_t *data, size_t count, bool final);
const char *hl_xml_error(XmlHandle raw);
int64_t hl_xml_line(XmlHandle raw);
int64_t hl_xml_column(XmlHandle raw);
const char *hl_xml_field(XmlHandle raw, int64_t index);
bool hl_xml_next(XmlHandle raw);
#endif
