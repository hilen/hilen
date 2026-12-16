//! Structs with a parent, like `Dog: Animal { .. }`: a child holds the
//! fields of its parents and takes their methods, but not their `text`,
//! their `json` and their operators.

use std::fs::read_to_string;

use super::{build, error, folder, freed, math, run, run_in};

const ANIMAL: &str = "Animal {
    name: Text
    legs: Z
}

Animal {
    walk = \"{name} walks\"

    rename Text {
        name = a
    }
}

Dog: Animal {
    breed: Text
}
";

fn with_animal(rest: &str) -> String {
    format!("{ANIMAL}\n{rest}")
}

#[test]
fn each_type_keeps_its_methods_before_the_next_type() {
    let source = with_animal(
        r#"Puppy: Dog {
    toy: Text
}

Dog {
    bark = "{name} barks"
}

Puppy {
    play = "{name} plays"
}

main {
    puppy = Puppy { name: "Rex" legs: 4 breed: "Beagle" toy: "ball" }
    print(puppy.walk)
    print(puppy.bark)
    print(puppy.play)
}
"#,
    );
    let (dir, output) = build(&source);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let c = read_to_string(dir.path().join("target/.c/main/main.c")).unwrap();
    let mut rest = c.as_str();
    for part in [
        "} Animal;",
        "drop_Animal(Animal *self) {",
        "Text_drop(self->name);",
        "Animal_walk(const Animal *self) {",
        "Animal_rename(Animal *self,",
        "} Dog;",
        "drop_Dog(Dog *self) {",
        "drop_Animal(&self->parent);",
        "Text_drop(self->breed);",
        "Dog_bark(const Dog *self) {",
        "} Puppy;",
        "drop_Puppy(Puppy *self) {",
        "drop_Dog(&self->parent);",
        "Text_drop(self->toy);",
        "Puppy_play(const Puppy *self) {",
        "static void math_main() {",
        "drop_Puppy(&puppy);",
    ] {
        rest = rest
            .split_once(part)
            .unwrap_or_else(|| panic!("{part}: {c}"))
            .1;
    }
    assert!(!c.contains("Text_drop(self->parent."), "{c}");
    assert!(!c.contains("void *ptr"), "{c}");
    assert_eq!(freed(&source), "Rex walks\nRex barks\nRex plays\n");
}

#[test]
fn a_collection_uses_adapters_for_typed_clone_and_drop() {
    let source = with_animal(
        r#"main {
    dog = Dog { name: "Rex" legs: 4 breed: "Beagle" }
    dogs = [dog.clone()]
    print(dogs[0].walk)
}
"#,
    );
    assert_eq!(freed(&source), "Rex walks\n");
    let (dir, output) = build(&source);
    assert!(output.status.success());
    let c = read_to_string(dir.path().join("target/.c/main/main.c")).unwrap();
    assert!(c.contains("clone_Dog(Dog *self) {"), "{c}");
    assert!(c.contains(".clone = clone_Dog_callback,"), "{c}");
    assert!(
        c.contains("clone_Dog_callback(void *ptr, const math_type *) {\n    clone_Dog(ptr);"),
        "{c}"
    );
    assert!(!c.contains("clone_Animal_callback"), "{c}");
    assert!(c.contains("drop_Dog(Dog *self) {"), "{c}");
    assert!(c.contains("drop_Dog(&dog);"), "{c}");
    assert!(c.contains(".release = drop_Dog_callback,"), "{c}");
    assert!(
        c.contains("drop_Dog_callback(void *ptr, const math_type *) {\n    drop_Dog(ptr);"),
        "{c}"
    );
    assert!(!c.contains("drop_Animal_callback"), "{c}");
}

#[test]
fn a_parent_drop_runs_once_after_the_child_moves() {
    let source = r#"Animal { name: Text }

Animal {
    drop {
        print("drop {name}")
    }
}

Dog: Animal { breed: Text }
Puppy: Dog { toy: Text }

main {
    puppy = Puppy { name: "Rex" breed: "Beagle" toy: "ball" }
    moved = puppy
    print(moved.toy)
}
"#;
    assert_eq!(freed(source), "ball\ndrop Rex\n");
}

#[test]
fn a_parent_with_one_field_receives_the_struct_for_reads_and_writes() {
    let source = r#"Animal {
    name: Text
}

Animal {
    walk = "{name} walks"

    rename Text {
        name = a
    }
}

Dog: Animal {
    breed: Text
}

main {
    dog = Dog { name: "Rex" breed: "Beagle" }
    print(dog.walk)
    dog.rename("Max")
    print(dog.walk)
    print(dog.breed)
}
"#;
    assert_eq!(run(source), "Rex walks\nMax walks\nBeagle\n");
    let (dir, output) = build(source);
    assert!(output.status.success());
    let c = read_to_string(dir.path().join("target/.c/main/main.c")).unwrap();
    assert!(
        c.contains("typedef struct Dog {\n    Animal parent;\n    Text breed;\n} Dog;"),
        "{c}"
    );
    assert!(c.contains("Animal_walk(const Animal *self)"), "{c}");
    assert!(c.contains("Animal_walk(&dog.parent)"), "{c}");
    assert!(c.contains("Animal_rename(Animal *self,"), "{c}");
    assert!(c.contains("Animal_rename(&dog.parent,"), "{c}");
    assert!(
        c.contains("} Dog;\n\nstatic void drop_Dog(Dog *self) {\n    drop_Animal(&self->parent);"),
        "{c}"
    );
    assert_eq!(c.matches("static void drop_Dog(").count(), 1, "{c}");
}

#[test]
fn a_field_named_parent_is_separate_from_the_embedded_parent() {
    let source = r#"Dog: Animal {
    parent: Text
}

Animal {
    names: [Text]
}

main {
    dog = Dog { names: ["Rex"] parent: "Sam" }
    other = dog.clone()
    other.names.append("Max")
    print(dog.names)
    print(other.names)
    print(other.parent)
}
"#;
    assert_eq!(freed(source), "[\"Rex\"]\n[\"Rex\" \"Max\"]\nSam\n");
}

#[test]
fn a_parent_method_changes_the_child_where_it_stands() {
    let source = with_animal(
        r#"Home {
    dog: Dog
}

main {
    dogs = [Dog { name: "Rex" legs: 4 breed: "lab" }]
    dogs[0].rename("Max")
    home = Home { dog: dogs[0].clone() }
    home.dog.rename("Bo")
    print(dogs)
    print(home)
    print(home.dog.walk)
}
"#,
    );
    assert_eq!(
        run(&source),
        "[Dog { name: \"Max\" legs: 4 breed: \"lab\" }]\nHome { dog: Dog { name: \"Bo\" legs: 4 breed: \"lab\" } }\nBo walks\n"
    );
}

#[test]
fn a_child_method_names_the_fields_and_methods_of_its_parents() {
    let source = with_animal(
        r#"Puppy: Dog {
    age: Z
}

Puppy {
    show = "{walk}, {breed}, {age}"

    grow {
        age++
        rename("old {name}")
    }
}

main {
    puppy = Puppy { breed: "pug" age: 1 name: "Bo" legs: 4 }
    puppy.grow()
    print(puppy.show)
    print(json(puppy))
}
"#,
    );
    assert_eq!(
        run(&source),
        "old Bo walks, pug, 2\n{\"name\":\"old Bo\",\"legs\":4,\"breed\":\"pug\",\"age\":2}\n"
    );
}

#[test]
fn text_json_and_operators_stay_with_their_struct() {
    let source = with_animal(
        r#"Animal {
    text = "the animal {name}"
    json = "\{\"animal\":{json(name)}}"
    - = Animal { name: name.clone() legs: -legs }
}

Dog {
    text = "the dog {name}"
    json = "\{\"dog\":{json(name)}}"
    - = Dog { name: name.clone() legs: -legs breed: breed.clone() }
}

Cat: Animal {
    lives: Z
}

Bird: Animal {
    text: Text
}

main {
    dog = Dog { name: "Rex" legs: 4 breed: "lab" }
    print(dog)
    print(-dog)
    print(json(dog))
    cat = Cat { name: "Tom" legs: 4 lives: 9 }
    print(cat)
    print(json(cat))
    print(Bird { name: "Kiwi" legs: 2 text: "tweet" })
}
"#,
    );
    assert_eq!(
        run(&source),
        r#"the dog Rex
the dog Rex
{"dog":"Rex"}
Cat { name: "Tom" legs: 4 lives: 9 }
{"name":"Tom","legs":4,"lives":9}
Bird { name: "Kiwi" legs: 2 text: "tweet" }
"#
    );
    let cat = "Cat: Animal {\n    lives: Z\n}\n\nAnimal {\n    text = \"the animal {name}\"\n    - = Animal { name: name.clone() legs: -legs }\n}\n\nmain {\n    cat = Cat { name: \"Tom\" legs: 4 lives: 9 }\n";
    assert_eq!(
        error(&with_animal(&format!("{cat}    print(cat.text)\n}}\n"))),
        "main.math:29:15: `Cat` has no field and no method `text`"
    );
    assert_eq!(
        error(&with_animal(&format!("{cat}    print(-cat)\n}}\n"))),
        "main.math:29:11: `-` is not defined for a `Cat`"
    );
}

#[test]
fn reflection_lists_the_methods_a_child_takes() {
    let source = with_animal(
        r#"Dog {
    bark = "{name} barks"
}

main {
    dog = Dog { name: "Rex" legs: 4 breed: "lab" }
    Dog.type {
        Struct(info) {
            print(info.fields.map(a.name))
            print(info.methods.map(a.name))
            info.method("walk") {
                Some(walk) print(walk.call(dog))
                None print("no walk")
            }
        }
        _ {}
    }
}
"#,
    );
    assert_eq!(
        run(&source),
        "[\"name\" \"legs\" \"breed\"]\n[\"bark\" \"walk\" \"rename\"]\nRex walks\n"
    );
}

#[test]
fn a_child_has_no_name_a_parent_has() {
    assert_eq!(
        error(&with_animal("Dog {\n    walk = \"{breed}\"\n}\n")),
        "main.math:19:5: `Dog` takes the method `walk` from `Animal`, so it cannot have its own `walk`"
    );
    assert_eq!(
        error(&with_animal(
            "Puppy: Dog {\n    age: Z\n}\n\nPuppy {\n    rename(first: Text, last: Text) {\n        name = first + last\n    }\n}\n"
        )),
        "main.math:23:5: `Puppy` takes the method `rename` from `Animal`, so it cannot have its own `rename`"
    );
    assert_eq!(
        error(&with_animal("Cat: Animal {\n    walk: Text\n}\n")),
        "main.math:19:5: `Cat` takes the method `walk` from `Animal`, so it cannot have a field `walk`"
    );
    assert_eq!(
        error(&with_animal("Cat: Animal {\n    legs: R\n}\n")),
        "main.math:19:5: `Animal` has a field `legs` already, so `Cat` cannot have one"
    );
}

#[test]
fn a_parent_is_a_struct_with_no_template() {
    assert_eq!(
        error("Ip {\n    V4\n    V6\n}\n\nHost: Ip {\n    name: Text\n}\n"),
        "main.math:6:7: `Ip` is an enum, so `Host` cannot have it as its parent"
    );
    assert_eq!(
        error("Pair {\n    first: T\n    second: T\n}\n\nNamed: Pair<R> {\n    name: Text\n}\n"),
        "main.math:6:8: `Pair` is a template, so `Named` cannot have it as its parent"
    );
    assert_eq!(
        error("Size: R {\n    unit: Text\n}\n"),
        "main.math:1:7: `R` is no struct, so `Size` cannot have it as its parent"
    );
    assert_eq!(
        error(&with_animal("Box: Animal {\n    held: T\n}\n")),
        "main.math:18:1: `Box` has a parent, so it cannot be a template"
    );
    assert_eq!(
        error("A: B {\n    x: R\n}\n\nB: A {\n    y: R\n}\n"),
        "main.math:1:1: `A` cannot be its own parent, but its parents lead back to it"
    );
    assert_eq!(
        error("Base {\n    x: R\n}\n\nShape: Base {\n    Circle\n}\n"),
        "main.math:6:5: `Shape` has a parent, so it is a struct and holds fields, no cases"
    );
    assert_eq!(
        error("Animal {\n    pet: Dog\n}\n\nDog: Animal {\n    breed: Text\n}\n"),
        "main.math:2:5: a struct cannot hold itself, but `Animal` holds itself through this field"
    );
}

#[test]
fn a_child_is_no_value_of_its_parent() {
    assert_eq!(
        error(&with_animal(
            "far Animal = a.walk\n\nmain {\n    print(far(Dog { name: \"Rex\" legs: 4 breed: \"lab\" }))\n}\n"
        )),
        "main.math:21:15: a `Animal` is needed here, but this is a `Dog`"
    );
}

#[test]
fn a_child_can_have_a_parent_of_a_library() {
    let geo = format!("{ANIMAL}\nDog {{\n    bark = \"{{name}} barks\"\n}}\n");
    let app = "Cat: geo.Animal {\n    lives: Z\n}\n\nmain {\n    cat = Cat { name: \"Tom\" legs: 4 lives: 9 }\n    cat.rename(\"Max\")\n    print(cat.walk)\n    dog = geo.Dog { name: \"Rex\" legs: 4 breed: \"lab\" }\n    print(dog.bark)\n    print(dog.walk)\n}\n";
    let prints = "Max walks\nRex barks\nRex walks\n";
    let dir = folder(&[
        ("geo/math.toml", "[package]\nname = \"geo\"\n"),
        ("geo/animals.math", &geo),
        ("geo/export.math", "Animal\nDog\n"),
        (
            "app/math.toml",
            "[package]\nname = \"app\"\n\n[dependencies]\ngeo = { path = \"../geo\" }\n",
        ),
        ("app/main.math", app),
        (
            "lib/math.toml",
            "[package]\nname = \"app\"\n\n[dependencies]\ngeo = { lib = \"../geo/geo.mathlib\" }\n",
        ),
        ("lib/main.math", app),
    ]);
    assert_eq!(run_in(&dir, "app"), prints);
    // A user of the library file reads the parent in its export.
    assert!(math(&dir, &["geo"]).status.success());
    assert_eq!(run_in(&dir, "lib"), prints);
}
