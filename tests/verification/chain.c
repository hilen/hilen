static Text copy_input(Text word) {
    Text t1 = word;
    h_retain_text(t1);
    Text t2 = h_copy_text(t1);
    h_drop_text(t1);
    Text named = t2;
    h_drop_text(word);
    Text t3 = named;
    named = (Text){0};
    return t3;
}

static Text copy_borrowed(Text word) {
    Text t2 = h_copy_text(word);
    Text named = t2;
    h_drop_text(word);
    Text t3 = named;
    named = (Text){0};
    return t3;
}

static Text copy_returned(Text word) {
    Text t2 = h_copy_text(word);
    Text named = t2;
    h_drop_text(word);
    return named;
}

static Text copy_named(Text word) {
    Text named = h_copy_text(word);
    h_drop_text(word);
    return named;
}
