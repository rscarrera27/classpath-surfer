//! Tantivy schema for symbols keyed by their originating JAR.

use tantivy::schema::*;

/// Build the symbol schema. Classpath membership deliberately does not appear
/// here; it is resolved through `manifest.json` at query time.
pub fn build_schema() -> Schema {
    let mut builder = Schema::builder();

    builder.add_text_field("gav", STRING | STORED);
    builder.add_text_field("jar", STRING | STORED);
    builder.add_text_field("symbol_kind", STRING | STORED | FAST);
    builder.add_text_field("fqn", STRING | STORED);
    builder.add_text_field("package", STRING | STORED);
    builder.add_text_field("class_name", STRING | STORED);

    builder.add_text_field("simple_name", TEXT | STORED);
    builder.add_text_field("name_parts", TEXT);
    builder.add_text_field("simple_name_rev", TEXT);
    builder.add_text_field("package_rev", STRING);

    builder.add_text_field("descriptor", STORED);
    builder.add_text_field("signature_java", STORED);
    builder.add_text_field("signature_kotlin", STORED);
    builder.add_text_field("access_flags", STRING | STORED);
    builder.add_text_field("access_level", STRING | STORED | FAST);
    builder.add_text_field("source", STRING | STORED);
    builder.add_text_field("source_path", STORED);
    builder.add_text_field("source_language", STRING | STORED);
    builder.add_text_field("source_file_name", STORED);

    builder.build()
}
