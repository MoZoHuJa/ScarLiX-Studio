mod commands;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![
            commands::app_get_environment,
            commands::sudp_validate_manifest,
            commands::sudp_sample_manifest,
            commands::theme_sample_tokens,
            commands::project_create,
            commands::project_open,
            commands::project_save,
            commands::project_validate,
            commands::project_get_summary,
            commands::theme_get_token_metadata,
            commands::theme_validate,
            commands::theme_plan_export,
            commands::theme_apply_export,
            commands::adapter_list,
            commands::adapter_get_manifest,
            commands::adapter_detect_environment,
            commands::adapter_get_capabilities,
            commands::adapter_validate_project,
            commands::adapter_plan_export,
            commands::adapter_apply_export,
            commands::widget_sample,
            commands::plugin_sample,
            commands::widget_validate,
            commands::plugin_validate,
            commands::permissions_list,
            commands::widget_plan_export,
            commands::widget_apply_export,
            commands::widget_compatibility_report,
            commands::ai_list_providers,
            commands::ai_validate_provider,
            commands::ai_preview_request,
            commands::ai_generate_proposal,
            commands::package_export,
            commands::package_inspect,
            commands::package_install_plan,
            commands::package_install_apply,
            commands::package_uninstall_plan,
            commands::package_uninstall_apply,
        ])
        .run(tauri::generate_context!())
        .expect("error while running ScarLiX Studio");
}
