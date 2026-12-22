static Text move_before(Text word) {
    Text t1 = word;
    word = (Text){0};
    return t1;
}

static Text move_after(Text word) {
    return word;
}

static uint8_t borrow_before(Text word) {
    Text t1 = word;
    h_retain_text(t1);
    uint8_t t2 = h_byte(t1, 0);
    h_drop_text(t1);
    return t2;
}

static uint8_t borrow_after(Text word) {
    return h_byte(word, 0);
}

static uint8_t keep_before(Text word) {
    Text t1 = word;
    h_retain_text(t1);
    h_drop_text(word);
    uint8_t t2 = h_byte(t1, 0);
    h_drop_text(t1);
    return t2;
}

static uint8_t keep_after(Text word) {
    Text t1 = word;
    h_retain_text(t1);
    h_drop_text(word);
    uint8_t t2 = h_byte(t1, 0);
    h_drop_text(t1);
    return t2;
}

static Text rename_before(Text word) {
    Text t7 = h_copy_text(word);
    h_drop_text(word);
    Text named = t7;
    return named;
}

static Text rename_after(Text word) {
    Text named = h_copy_text(word);
    h_drop_text(word);
    return named;
}

static Text forward_before(Text word) {
    Text t9 = h_copy_text(word);
    return t9;
}

static Text forward_after(Text word) {
    return h_copy_text(word);
}

static bool both_before(int *trace, bool left, bool right) {
    bool t10 = first_test(trace, left);
    if (t10) {
        t10 = second_test(trace, right);
    }
    return t10;
}

static bool both_after(int *trace, bool left, bool right) {
    return first_test(trace, left) && second_test(trace, right);
}

static bool either_before(int *trace, bool left, bool right) {
    bool t10 = first_test(trace, left);
    if (!t10) {
        t10 = second_test(trace, right);
    }
    return t10;
}

static bool either_after(int *trace, bool left, bool right) {
    return first_test(trace, left) || second_test(trace, right);
}

static void loop_before(Text word, int64_t *checks, int64_t limit, int64_t skip, int64_t stop) {
    for (;;) {
        if (!more_steps(checks, limit)) break;
        h_retain_text(word);
        h_drop_text(word);
        if (*checks == skip) continue;
        if (*checks == stop) break;
    }
}

static void loop_after(Text word, int64_t *checks, int64_t limit, int64_t skip, int64_t stop) {
    while (more_steps(checks, limit)) {
        h_retain_text(word);
        h_drop_text(word);
        if (*checks == skip) continue;
        if (*checks == stop) break;
    }
}

static Text literal_before(void) {
    Text t4 = h_text("stone");
    h_retain_text(t4);
    h_drop_text(t4);
    return t4;
}

static Text literal_after(void) {
    return h_text("stone");
}

static HFunction plain_before(void) {
    HFunction t6 = {.invoke = h_invoke6};
    h_retain_function(t6);
    h_drop_function(t6);
    return t6;
}

static HFunction plain_after(void) {
    return (HFunction){.invoke = h_invoke6};
}

static bool retry_before(int *trace, bool left, bool right) {
    bool t10 = first_test(trace, left);
    if (t10) {
        bool t11 = second_test(trace, right);
        t10 = t11;
    }
    return t10;
}

static bool retry_after(int *trace, bool left, bool right) {
    return first_test(trace, left) && second_test(trace, right);
}

static void repeated_before(Text word, int64_t *checks, int64_t limit) {
    for (;;) {
        bool t9 = more_steps(checks, limit);
        if (!t9) break;
        Text t1 = word;
        h_retain_text(t1);
        h_byte(t1, 0);
        h_drop_text(t1);
    }
}

static void repeated_after(Text word, int64_t *checks, int64_t limit) {
    while (more_steps(checks, limit)) {
        h_byte(word, 0);
    }
}
