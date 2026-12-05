//! Routing for built-in third-party Responses providers whose model catalogs ship with Codex.
//!
//! xAI, OpenRouter, and Hugging Face serve OpenAI-compatible Responses endpoints, but none of
//! their public `/models` endpoints expose the Codex-specific metadata (reasoning levels, tool
//! mode, truncation policy, instructions) that the model picker and request builder need.

use std::path::PathBuf;
use std::sync::Arc;

use codex_login::AuthManager;
use codex_login::CodexAuth;
use codex_model_provider_info::ModelProviderInfo;
use codex_models_manager::manager::SharedModelsManager;
use codex_models_manager::manager::StaticModelsManager;
use codex_protocol::openai_models::ModelsResponse;

use crate::ProviderCapabilities;
use crate::RemoteCompactionSupport;
use crate::provider::ModelProvider;
use crate::provider::ModelProviderFuture;
use crate::provider::ProviderAccountResult;
use crate::provider::ProviderAccountState;

/// Which bundled catalog backs a provider.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum BundledCatalog {
    Xai,
    OpenRouter,
    HuggingFace,
}

impl BundledCatalog {
    /// Model used for background work (approval review and memory) on this provider.
    fn auxiliary_model(self) -> &'static str {
        match self {
            Self::Xai => "grok-4.7",
            // Strong coding results at a small fraction of the flagship price.
            Self::OpenRouter => "deepseek/deepseek-v4.1-flash-1017",
            Self::HuggingFace => "deepseek-ai/DeepSeek-V4-Pro",
        }
    }

    fn models(self) -> ModelsResponse {
        let (label, parsed) = match self {
            Self::Xai => ("xAI", codex_models_manager::bundled_xai_models_response()),
            Self::OpenRouter => (
                "OpenRouter",
                codex_models_manager::bundled_openrouter_models_response(),
            ),
            Self::HuggingFace => (
                "Hugging Face",
                codex_models_manager::bundled_huggingface_models_response(),
            ),
        };
        parsed.unwrap_or_else(|error| panic!("bundled {label} models.json should parse: {error}"))
    }
}

/// Runtime provider for a hosted Responses API whose model metadata is bundled with Codex.
#[derive(Clone, Debug)]
pub(crate) struct BundledCatalogModelProvider {
    info: ModelProviderInfo,
    auth_manager: Option<Arc<AuthManager>>,
    catalog: BundledCatalog,
}

impl BundledCatalogModelProvider {
    pub(crate) fn new(
        provider_info: ModelProviderInfo,
        auth_manager: Option<Arc<AuthManager>>,
        catalog: BundledCatalog,
    ) -> Self {
        Self {
            info: provider_info,
            auth_manager,
            catalog,
        }
    }

    async fn auth(&self) -> Option<CodexAuth> {
        match self.auth_manager.as_ref() {
            Some(auth_manager) => auth_manager.auth().await,
            None => None,
        }
    }
}

impl ModelProvider for BundledCatalogModelProvider {
    fn info(&self) -> &ModelProviderInfo {
        &self.info
    }

    fn capabilities(&self) -> ProviderCapabilities {
        ProviderCapabilities {
            // These providers return encrypted or raw reasoning instead of OpenAI summaries.
            reasoning_summaries: false,
            image_generation: false,
            web_search: false,
            external_web_access: false,
            remote_compaction: RemoteCompactionSupport::Unsupported,
        }
    }

    fn approval_review_preferred_model(&self) -> &'static str {
        self.catalog.auxiliary_model()
    }

    fn memory_extraction_preferred_model(&self) -> &'static str {
        self.catalog.auxiliary_model()
    }

    fn memory_consolidation_preferred_model(&self) -> &'static str {
        self.catalog.auxiliary_model()
    }

    fn auth_manager(&self) -> Option<Arc<AuthManager>> {
        self.auth_manager.clone()
    }

    fn auth(&self) -> ModelProviderFuture<'_, Option<CodexAuth>> {
        Box::pin(BundledCatalogModelProvider::auth(self))
    }

    fn account_state(&self) -> ProviderAccountResult {
        Ok(ProviderAccountState {
            // API keys for these providers are environment-scoped, not Codex account credentials.
            account: None,
            requires_openai_auth: false,
        })
    }

    fn models_manager(
        &self,
        _codex_home: PathBuf,
        config_model_catalog: Option<ModelsResponse>,
    ) -> SharedModelsManager {
        let origin = if config_model_catalog.is_some() {
            codex_models_manager::ModelOrigin::ExplicitConfig
        } else {
            codex_models_manager::ModelOrigin::Provider
        };
        let catalog = self.catalog;
        Arc::new(StaticModelsManager::new(
            self.auth_manager.clone(),
            config_model_catalog.unwrap_or_else(|| catalog.models()),
            origin,
        ))
    }

    fn models_manager_without_cache(
        &self,
        config_model_catalog: Option<ModelsResponse>,
    ) -> SharedModelsManager {
        self.models_manager(PathBuf::new(), config_model_catalog)
    }
}
