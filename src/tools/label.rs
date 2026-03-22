use crate::classifier::Example;
use crate::tools::state::MlState;

/// Label a code example for classifier training.
pub fn run(state: &MlState, code: &str, label: &str, name: Option<&str>) -> String {
    let classifier_name = name.unwrap_or("default");
    let mut classifier = state.classifier.lock().unwrap();
    let example = Example {
        code: code.to_string(),
        label: label.to_string(),
    };

    match classifier.train_step(&example) {
        Ok(loss) => {
            // Auto-save head to disk.
            if let Err(e) = state.store.save(classifier_name, classifier.head()) {
                return format!("trained but failed to save: {e}");
            }

            // Update active name.
            *state.active_name.lock().unwrap() = classifier_name.to_string();

            format!(
                "trained on example (label: \"{}\", loss: {:.4})\nclassifier \"{}\": {} labels {:?}",
                label,
                loss,
                classifier_name,
                classifier.labels().len(),
                classifier.labels()
            )
        }
        Err(e) => format!("training error: {e}"),
    }
}
