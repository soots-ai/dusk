//! Checks that the web client writes colours only in its theme file.
//! It lives beside the server so that its own list of colours is not client code.

use std::{env, fs, path::Path};

/// Client files that can carry a colour.
const CODE: [&str; 5] = ["rs", "css", "html", "js", "svg"];
/// The theme, and the icon: a picture of its own, which the theme cannot reach.
/// These two files of the client folder only, not others of the same name.
const EXEMPT: [&str; 2] = ["theme.css", "favicon.svg"];

const FUNCTIONS: [&str; 9] = [
    "rgb", "rgba", "hsl", "hsla", "hwb", "lab", "lch", "oklab", "oklch",
];

/// Properties whose value can be a colour. Custom properties count too.
const PROPERTIES: [&str; 10] = [
    "accent",
    "background",
    "border",
    "caret",
    "color",
    "decoration",
    "fill",
    "outline",
    "shadow",
    "stroke",
];

const NAMES: &str = "aliceblue antiquewhite aqua aquamarine azure beige bisque black \
    blanchedalmond blue blueviolet brown burlywood cadetblue chartreuse chocolate coral \
    cornflowerblue cornsilk crimson cyan darkblue darkcyan darkgoldenrod darkgray darkgreen \
    darkgrey darkkhaki darkmagenta darkolivegreen darkorange darkorchid darkred darksalmon \
    darkseagreen darkslateblue darkslategray darkslategrey darkturquoise darkviolet deeppink \
    deepskyblue dimgray dimgrey dodgerblue firebrick floralwhite forestgreen fuchsia gainsboro \
    ghostwhite gold goldenrod gray green greenyellow grey honeydew hotpink indianred indigo \
    ivory khaki lavender lavenderblush lawngreen lemonchiffon lightblue lightcoral lightcyan \
    lightgoldenrodyellow lightgray lightgreen lightgrey lightpink lightsalmon lightseagreen \
    lightskyblue lightslategray lightslategrey lightsteelblue lightyellow lime limegreen linen \
    magenta maroon mediumaquamarine mediumblue mediumorchid mediumpurple mediumseagreen \
    mediumslateblue mediumspringgreen mediumturquoise mediumvioletred midnightblue mintcream \
    mistyrose moccasin navajowhite navy oldlace olive olivedrab orange orangered orchid \
    palegoldenrod palegreen paleturquoise palevioletred papayawhip peachpuff peru pink plum \
    powderblue purple rebeccapurple red rosybrown royalblue saddlebrown salmon sandybrown \
    seagreen seashell sienna silver skyblue slateblue slategray slategrey snow springgreen \
    steelblue tan teal thistle tomato turquoise violet wheat white whitesmoke yellow yellowgreen";

/// Words that can stand beside a colour in a style value, such as a border or a gradient.
const VALUE_WORDS: &str = "at bottom center circle conic-gradient currentcolor dashed dotted \
    double drop-shadow ellipse groove hidden important in inset left linear-gradient medium \
    none outset overline radial-gradient ridge right solid thick thin to top transparent \
    underline var wavy";

fn in_word(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '-' || c == '_'
}

/// The raw colours written in a piece of code.
fn raw_colours(code: &str) -> Vec<String> {
    let code = code.to_ascii_lowercase();
    let mut found = Vec::new();

    for (at, _) in code.match_indices('#') {
        let rest = &code[at + 1..];
        let digits = rest.chars().take_while(char::is_ascii_hexdigit).count();
        if matches!(digits, 3 | 4 | 6 | 8)
            && !rest[digits..].starts_with(in_word)
            // A numbered character reference of HTML.
            && !code[..at].ends_with('&')
        {
            found.push(code[at..=at + digits].to_string());
        }
    }

    let mut start = 0;
    for (at, c) in code.char_indices().chain([(code.len(), ' ')]) {
        if in_word(c) {
            continue;
        }
        let word = &code[start..at];
        let (before, after) = (&code[..start], &code[at..]);
        start = at + c.len_utf8();

        let function = c == '(' && FUNCTIONS.contains(&word);
        let named = is_name(word) && (in_quoted_value(before, after) || is_colour_value(before));
        if function || named {
            found.push(word.to_string());
        }
    }
    found
}

fn is_name(word: &str) -> bool {
    NAMES.split_whitespace().any(|name| name == word)
}

/// Whether the word between `before` and `after` stands in a quoted string that holds only a
/// style value, such as "red" or "1px solid red", and no other text.
fn in_quoted_value(before: &str, after: &str) -> bool {
    ['"', '\''].into_iter().any(|quote| {
        let (Some((_, head)), Some((tail, _))) =
            (before.rsplit_once(quote), after.split_once(quote))
        else {
            return false;
        };
        // The code between two strings starts like this, and a value never does.
        !head.trim_start().starts_with([',', ')', ';', ':', '='])
            && is_value(head)
            && is_value(tail)
    })
}

/// Whether every part of the text can belong to a style value.
fn is_value(text: &str) -> bool {
    text.split(|c: char| c.is_whitespace() || ",()/!;\\".contains(c))
        .all(|part| {
            let number = part.trim_start_matches(['-', '+', '.']);
            part.is_empty()
                || number.starts_with(|c: char| c.is_ascii_digit())
                // A custom property, or a place that `format!` fills.
                || part.starts_with("--")
                || part.starts_with('{')
                || is_name(part)
                || VALUE_WORDS.split_whitespace().any(|value| value == part)
        })
}

/// Whether what follows `before` belongs to the value of a property that takes a colour.
fn is_colour_value(before: &str) -> bool {
    let statement = before.rsplit([';', '{', '}']).next().unwrap_or(before);
    statement.match_indices([':', '=']).any(|(at, _)| {
        let name = statement[..at].trim_end_matches(|c: char| c.is_whitespace() || c == '"');
        let name = name.rsplit(|c| !in_word(c)).next().unwrap_or(name);
        name.starts_with("--") || PROPERTIES.iter().any(|property| name.contains(property))
    })
}

fn check(client: &Path, folder: &Path, checked: &mut usize, found: &mut Vec<String>) {
    for entry in fs::read_dir(folder).expect("the client folder can be listed") {
        let path = entry.expect("the client folder can be listed").path();
        if path.is_dir() {
            if path != client.join("target") {
                check(client, &path, checked, found);
            }
            continue;
        }
        let extension = path.extension().and_then(|e| e.to_str()).unwrap_or("");
        if !CODE.contains(&extension) || EXEMPT.iter().any(|name| path == client.join(name)) {
            continue;
        }
        let code = fs::read_to_string(&path).expect("a client file can be read");
        *checked += 1;
        for colour in raw_colours(&code) {
            found.push(format!("{}: {colour}", path.display()));
        }
    }
}

#[test]
fn raw_colour_is_only_in_the_theme() {
    let server = env::var("CARGO_MANIFEST_DIR").expect("cargo names the package folder");
    let client = Path::new(&server).join("../client");
    let (mut checked, mut found) = (0, Vec::new());
    check(&client, &client, &mut checked, &mut found);
    assert!(checked > 0, "no client file was checked");
    assert!(
        found.is_empty(),
        "colours belong in theme.css, under a name:\n{}",
        found.join("\n")
    );
}

#[test]
fn raw_colour_is_told_from_other_text() {
    for code in [
        "a { color: #A1B2C3; }",
        "a { border: 1px solid rgb(1, 2, 3) }",
        "a { color: hsl(120, 50%, 50%); }",
        "a { background: linear-gradient(to right, var(--color-surface), Tomato); }",
        r#"view! { <p style:color="red"/> }"#,
        r#"const STYLE: &str = "color: tomato;";"#,
        r#"view! { <p style=("border", "1px solid red")></p> }"#,
        r#"const A: &str = "1px solid red";"#,
    ] {
        assert!(!raw_colours(code).is_empty(), "missed in {code}");
    }
    for code in [
        "a { color: var(--color-text); white-space: nowrap; }",
        r##"<a href="#/risks">"Red risks"</a>"##,
        "#[component] fn tan() {}",
        "<p>&#160;</p>",
    ] {
        assert_eq!(raw_colours(code), Vec::<String>::new(), "found in {code}");
    }
}
