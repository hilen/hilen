#include "hilen_desktop.h"
#include <stdint.h>
#include <stdbool.h>
#include <string.h>
#include <stdlib.h>

typedef struct HkCode {
    const char *name;
    int mac, scan;
} HkCode;

static const HkCode hk_codes[] = {
    {"a",0,30},{"b",11,48},{"c",8,46},{"d",2,32},{"e",14,18},{"f",3,33},
    {"g",5,34},{"h",4,35},{"i",34,23},{"j",38,36},{"k",40,37},{"l",37,38},
    {"m",46,50},{"n",45,49},{"o",31,24},{"p",35,25},{"q",12,16},{"r",15,19},
    {"s",1,31},{"t",17,20},{"u",32,22},{"v",9,47},{"w",13,17},{"x",7,45},
    {"y",16,21},{"z",6,44},{"0",29,11},{"1",18,2},{"2",19,3},{"3",20,4},
    {"4",21,5},{"5",23,6},{"6",22,7},{"7",26,8},{"8",28,9},{"9",25,10},
    {"space",49,57},{"enter",36,28},{"tab",48,15},{"escape",53,1},
    {"backspace",51,14},{"minus",27,12},{"equal",24,13},{"comma",43,51},
    {"period",47,52},{"slash",44,53},{"backquote",50,41},{NULL,0,0}
};

static const HkCode *hk_code(const char *s) {
    if (strlen(s)==4 && !strncmp(s,"key",3) && s[3]>='a' && s[3]<='z') s+=3;
    if (strlen(s)==6 && !strncmp(s,"digit",5) && s[5]>='0' && s[5]<='9') s+=5;
    for (const HkCode *c=hk_codes; c->name; ++c)
        if (!strcmp(c->name,s)) return c;
    return NULL;
}
HILEN_CALL bool hk_valid(const char *s) { return hk_code(s)!=NULL; }
static _Thread_local const char *hk_problem;
HILEN_CALL const char* hk_error(void) { return hk_problem; }
static bool hk_fail(const char *message) { hk_problem=message; return false; }

#if defined(__ENVIRONMENT_MAC_OS_X_VERSION_MIN_REQUIRED__)
#define FileInfo CarbonFileInfo
#include <Carbon/Carbon.h>
#undef FileInfo
#include <pthread.h>
__asm__(".linker_option \"-framework\", \"Carbon\"");

typedef struct HkKey {
    int refs, pending;
    bool active;
    EventHotKeyRef key;
    struct HkKey *next;
    EventHotKeyID id;
} HkKey;

static HkKey *hk_keys;
static EventHandlerRef hk_handler;

static OSStatus hk_event(EventHandlerCallRef call, EventRef event, void *data) {
    EventHotKeyID id;
    if (!GetEventParameter(event,kEventParamDirectObject,typeEventHotKeyID,NULL,sizeof(id),NULL,&id)) {
        for (HkKey *k=hk_keys;k;k=k->next) {
            if (k->id.signature!=id.signature || k->id.id!=id.id) continue;
            if (k->pending<INT32_MAX) ++k->pending;
            return noErr;
        }
    }
    return CallNextEventHandler(call,event);
}

static void hk_idle(void) {
    if (!hk_keys && hk_handler && !RemoveEventHandler(hk_handler)) hk_handler=NULL;
}

static bool hk_bind(HkKey *k, const HkCode *code, int flags) {
    if (!pthread_main_np()) return hk_fail("register shortcuts on the Mac main thread");
    static UInt32 next;
    k->id=(EventHotKeyID){0x484c484b,++next};
    UInt32 mods=(flags&1?controlKey:0)|(flags&2?shiftKey:0)|(flags&4?optionKey:0)|(flags&8?cmdKey:0);
    EventTypeSpec type={kEventClassKeyboard,kEventHotKeyPressed};
    EventTargetRef target=GetApplicationEventTarget();
    if (!hk_handler && InstallEventHandler(target,hk_event,1,&type,NULL,&hk_handler))
        return hk_fail("cannot install Mac shortcut handler");
    if (RegisterEventHotKey(code->mac,mods,k->id,target,0,&k->key)) {
        hk_idle();
        return hk_fail("shortcut reserved or already registered");
    }
    k->next=hk_keys;
    hk_keys=k;
    return true;
}
static bool hk_unbind(HkKey *k) {
    if (!pthread_main_np()) return hk_fail("remove shortcuts on the Mac main thread");
    if (k->key && UnregisterEventHotKey(k->key)) return hk_fail("cannot release shortcut");
    HkKey **slot=&hk_keys;
    while (*slot && *slot!=k) slot=&(*slot)->next;
    if (*slot) *slot=k->next;
    hk_idle();
    return true;
}
static int hk_next(HkKey *k) {
    if (!pthread_main_np()) { hk_fail("poll on the Mac main thread"); return -1; }
    EventTypeSpec type={kEventClassKeyboard,kEventHotKeyPressed};
    EventRef event;
    if (!k->pending && !ReceiveNextEvent(1,&type,0,true,&event)) {
        SendEventToEventTarget(event,GetEventDispatcherTarget());
        ReleaseEvent(event);
    }
    if (!k->pending) return 0;
    --k->pending;
    return 1;
}
#else
typedef struct HkKey { int refs; bool active; } HkKey;
static bool hk_bind(HkKey *key, const HkCode *code, int flags) {
    return hk_fail("global shortcuts unavailable");
}
static bool hk_unbind(HkKey *key) { return true; }
static int hk_next(HkKey *key) { return -1; }
#endif


HILEN_CALL HkKey* hk_open(const char *name, int32_t flags) {
    if (!hk_valid(name)) { hk_fail("invalid shortcut key"); return NULL; }
    HkKey *key=calloc(1,sizeof(*key));
    if (!key) { hk_fail("out of memory"); return NULL; }
    if (!hk_bind(key,hk_code(name),flags)) { free(key); return NULL; }
    key->refs=1;
    key->active=true;
    return key;
}
HILEN_CALL void hk_keep(HkKey *key) { ++key->refs; }
HILEN_CALL bool hk_close(HkKey *key) {
    if (key->active && !hk_unbind(key)) return false;
    key->active=false;
    return true;
}
HILEN_CALL void hk_drop(HkKey *key) {
    if (!--key->refs && hk_close(key)) free(key);
}
HILEN_CALL int32_t hk_poll(HkKey *key) {
    if (key->active) return hk_next(key);
    hk_fail("shortcut removed");
    return -1;
}
