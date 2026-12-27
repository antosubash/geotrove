use laravel::validation::{Field, RuleError, ValidationRule};

/// Text that PostgreSQL can store. It refuses the NUL character, which would end in an error page.
pub struct Storable;

impl ValidationRule for Storable {
    async fn validate(&self, field: &Field<'_>) -> Result<(), RuleError> {
        match field.value.and_then(|value| value.as_str()) {
            Some(text) if text.contains('\0') => {
                Err(field.reject("The :attribute field contains a character that cannot be stored."))
            }
            _ => Ok(()),
        }
    }
}
