//! A struct with a parent, like `Dog: Animal { .. }`, takes the fields and
//! the methods of its parents, but not their `text` and `json`.

use super::*;

const ANIMALS: &str = r#"Animal {
    name: Text
    legs: I64
}

Animal {
    walk = "{name} walks"
    text = "the animal {name}"
    json = "{name}"
}

Dog: Animal {
    breed: Text
}

Dog {
    bark = "{name} barks on {legs} legs"
}

Puppy: Dog {
    age: I64
}

main {
    dog = Dog { name: "Rex" legs: 4 breed: "lab" }
    print(dog.walk)
    print(dog.name)
    puppy = Puppy { name: "Bo" legs: 4 breed: "pug" age: 1 }
    print(puppy.age)
}
"#;

#[test]
fn a_child_struct_is_no_constant() {
    let index = index(ANIMALS);
    assert!(index.constants.is_empty());
    let parent = |name: &str| {
        let item = index.structs.iter().find(|item| item.name == name);
        item.and_then(|item| item.parent.clone())
    };
    assert_eq!(parent("Dog").as_deref(), Some("Animal"));
    assert_eq!(parent("Puppy").as_deref(), Some("Dog"));
    assert_eq!(parent("Animal"), None);
    assert_eq!(
        symbol(&index, ANIMALS, "Animal {\n    breed", 0),
        Symbol::Type(Ty::Struct("Animal".to_string()))
    );
}

#[test]
fn a_name_a_child_takes_leads_to_its_parent() {
    let index = index(ANIMALS);
    let known = alone(&index);
    let walk = symbol(&index, ANIMALS, "walk)", 0);
    let defined = byte(ANIMALS, "walk =", 0);
    assert_eq!(
        known.definition(&walk),
        Some((Home::Here, defined..defined + 4))
    );
    let name = symbol(&index, ANIMALS, "name)", 0);
    let defined = byte(ANIMALS, "name: Text", 0);
    assert_eq!(
        known.definition(&name),
        Some((Home::Here, defined..defined + 4))
    );
    assert_eq!(known.describe(&name, ANIMALS).unwrap(), "name: Text");
    // A bare name in a method of the child.
    let bare = symbol(&index, ANIMALS, "legs} legs", 0);
    let defined = byte(ANIMALS, "legs: I64", 0);
    assert_eq!(
        known.definition(&bare),
        Some((Home::Here, defined..defined + 4))
    );
}

#[test]
fn a_child_offers_what_it_takes_from_its_parents() {
    let index = index(ANIMALS);
    let known = alone(&index);
    let at = |word: &str| byte(ANIMALS, word, 0) + word.len();
    assert_eq!(
        labels(&known.offers(at("puppy."), ANIMALS)),
        ["name", "legs", "breed", "age", "walk", "bark"]
    );
    let typed = format!(
        "{}main {{\n    puppy = Puppy {{ age: 1 b\n",
        &ANIMALS[..byte(ANIMALS, "main", 0)]
    );
    let index = self::index(&typed);
    let at = byte(&typed, "1 b", 0) + 3;
    assert_eq!(
        labels(&alone(&index).offers(at, &typed)),
        ["name", "legs", "breed"]
    );
}
