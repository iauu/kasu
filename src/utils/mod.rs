
#[cfg(feature = "audio_vis")]
pub mod generate_pcm;
#[cfg(feature = "audio_vis")]
pub mod visualizer;

use std::collections::HashMap;
use minijinja::syntax::SyntaxConfig;
use minijinja::{context, Environment, Error};

pub fn render_template(template: &str, mapping: HashMap<&str, String>) -> String {
    if template.len() > 10_000 {
        panic!("template length limit exceeded");
    }

    let mut env = Environment::new();
    env.set_fuel(Some(5000));
    env.set_recursion_limit(16);

    let syntax = SyntaxConfig::builder().variable_delimiters("{", "}").build().unwrap();

    env.set_syntax(syntax);

    // env.remove_filter("format");
    // env.remove_filter("range");
    // env.remove_filter("indent");
    // env.remove_filter("center");

    env.render_str(template, mapping).unwrap()
}