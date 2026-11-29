pub(in crate::node) fn is_valid_app_user_model_id(value: &str) -> bool {
    let Some((package, application)) = value.split_once('!') else {
        return false;
    };
    let Some((package_name, publisher_id)) = package.split_once('_') else {
        return false;
    };

    !package_name.is_empty()
        && !publisher_id.is_empty()
        && !application.is_empty()
        && value.chars().filter(|character| *character == '!').count() == 1
        && value
            .chars()
            .all(|character| !matches!(character, '\\' | '/' | ':'))
}

#[cfg(test)]
#[path = "is_valid_app_user_model_id_tests.rs"]
mod tests;
