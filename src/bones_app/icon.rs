use colored::Colorize;
use log::info;
use nerd_font_symbols::{cod, md};

pub trait GarmmarIcon {
    fn icon(&self) -> String;
}

impl GarmmarIcon for String {
    fn icon(&self) -> String {
        match self.as_str() {
            "method_declaration"
            | "function_item"
            | "function_definition"
            | "function_declarator" => format!("{} ", md::MD_FUNCTION_VARIANT).red(),
            "namespace_definition" => format!("{} ", cod::COD_SYMBOL_NAMESPACE).red(),
            "class_specifier" => format!("{} ", cod::COD_SYMBOL_CLASS).green(),
            "impl_item" => format!("{} ", cod::COD_SYMBOL_CLASS).green(),
            "type_declaration" | "struct_item" => {
                format!("{} ", cod::COD_SYMBOL_STRUCTURE).yellow()
            }
            "trait_item" => format!("{} ", cod::COD_SYMBOL_INTERFACE).blue(),
            "mod_item" => format!("{} ", md::MD_CODE_BRACES_BOX).yellow(),
            "static_item" => format!("{} ", cod::COD_SYMBOL_CONSTANT).cyan(),
            "const_item" => format!("{} ", cod::COD_SYMBOL_CONSTANT).cyan(),
            "enum_item" => format!("{} ", cod::COD_SYMBOL_ENUM).cyan(),
            "enum_variant" => format!("{} ", cod::COD_SYMBOL_ENUM_MEMBER).cyan(),
            _ => {
                info!("unknown grammar_name: {}", self);
                format!("{} ", cod::COD_SYMBOL_MISC).normal()
            }
        }
        .to_string()
    }
}
