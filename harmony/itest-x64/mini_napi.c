#include <napi/native_api.h>

static napi_value Init(napi_env env, napi_value exports) {
    napi_deferred deferred = NULL;
    napi_value promise = NULL;
    napi_create_promise(env, &deferred, &promise);
    return exports;
}

static napi_module miniModule = {
    .nm_version = 1,
    .nm_flags = 0,
    .nm_filename = NULL,
    .nm_register_func = Init,
    .nm_modname = "mini",
    .nm_priv = NULL,
    .reserved = {0},
};

__attribute__((constructor)) static void RegisterMiniModule(void) {
    napi_module_register(&miniModule);
}
