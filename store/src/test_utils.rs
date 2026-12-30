#[cfg(test)]
pub mod db_ops {
    pub fn frost_credentials_db_path() -> String {
        let dir_path = workspace_dir_path();

        // Start every run with an empty folder, whether or not it was there before
        let _ = std::fs::remove_dir_all(&dir_path);
        std::fs::create_dir_all(&dir_path).unwrap();

        dir_path + "/FrostCredentials"
    }

    pub fn workspace_dir_path() -> String {
        let mut dir_path = std::env!("CARGO_WORKSPACE_DIR").to_string();
        dir_path.push_str("/target/Storage");

        dir_path
    }
}
