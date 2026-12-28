// SnapInk's CPU translation helper. This process has only local model access
// and length-prefixed UTF-8 pipes. It exits when the caller closes stdin.
#include "llama.h"
#include <algorithm>
#include <cstdint>
#include <cstdio>
#include <filesystem>
#ifdef _WIN32
#include <fcntl.h>
#include <io.h>
#endif
#include <string>
#include <thread>
#include <vector>

constexpr int kContext = 4096;
constexpr int kBatch = 64;
constexpr uint32_t kMaxBytes = 16384;

static bool tokens(const llama_vocab* vocab, std::vector<llama_token>& ids,
                   const std::string& text, bool special) {
    llama_token buf[kContext];
    const int n = llama_tokenize(vocab, text.data(), int(text.size()), buf,
                                 kContext, false, special);
    if (n <= 0) return false;
    ids.insert(ids.end(), buf, buf + n);
    return true;
}

static bool generate(llama_model* model, llama_context*& ctx, llama_batch_ext*& batch,
                     llama_sampler* sampler, const std::string& request, std::string& answer) {
    const auto* vocab = llama_model_get_vocab(model);
    // Only the model's delimiters are special. OCR data is always literal.
    std::vector<llama_token> ids;
    if (!tokens(vocab, ids, "<｜hy_begin▁of▁sentence｜><｜hy_User｜>", true) ||
        !tokens(vocab, ids, request, false) ||
        !tokens(vocab, ids, "<｜hy_Assistant｜>", true) ||
        ids.size() > 2600) return false;

    const int limit = std::min(1450, int(ids.size()) * 4 + 48);
    // Reserve space for the entire possible reply, growing only for longer
    // prompts. Avoid allocating a full 4096-token cache for short UI labels.
    int capacity = 512;
    while (capacity < int(ids.size()) + limit) capacity *= 2;
    if (!ctx || llama_n_ctx(ctx) < unsigned(capacity)) {
        if (batch) llama_batch_ext_free(batch);
        batch = nullptr;
        if (ctx) llama_free(ctx);
        auto settings = llama_context_default_params();
        settings.n_ctx = capacity;
        settings.n_batch = settings.n_ubatch = kBatch;
        // Prompt processing is compute bound, while generation saturates
        // memory bandwidth earlier. Keep headroom for foreground applications.
        const auto cpus = std::max(1u, std::thread::hardware_concurrency());
        settings.n_threads_batch = std::min(8u, std::min(cpus, std::max(4u, cpus / 2)));
        settings.n_threads = std::min(6, settings.n_threads_batch);
        ctx = llama_init_from_model(model, settings);
        if (!ctx) return false;
    }
    if (!batch) batch = llama_batch_ext_init(ctx);
    if (!batch) return false;
    llama_memory_clear(llama_get_memory(ctx), false);
    llama_sampler_reset(sampler);
    int pos = 0;
    for (int generated = 0; generated < limit; ) {
        llama_batch_ext_clear(batch);
        int count = std::min(kBatch, int(ids.size()) - pos);
        for (int i = 0; i < count; ++i) {
            const int idx = llama_batch_ext_add_token(batch, 0, ids[pos]);
            llama_pos p = pos++;
            if (idx < 0 || !llama_batch_ext_set_pos(batch, idx, &p)) return false;
        }
        if (!llama_batch_ext_set_output_logits(batch, count - 1, true) ||
            llama_process(ctx, LLAMA_PROCESS_TYPE_DECODE, batch)) return false;
        if (pos < int(ids.size())) continue;
        auto id = llama_sampler_sample(sampler, ctx, -1);
        if (llama_vocab_is_eog(vocab, id)) return !answer.empty();
        char piece[1024];
        int n = llama_token_to_piece(vocab, id, piece, sizeof(piece), 0, true);
        if (n <= 0 || answer.size() + n > kMaxBytes) return false;
        const std::string token(piece, n);
        if (token.rfind("<｜hy_", 0) == 0) return !answer.empty();
        answer += token;
        ids.push_back(id);
        ++generated;
    }
    return false; // Never display a silently truncated translation.
}

#ifdef _WIN32
int wmain(int argc, wchar_t** argv) {
#else
int main(int argc, char** argv) {
#endif
    if (argc != 2) return 1;
    const auto path = std::filesystem::path(argv[1]).u8string();
#ifdef _WIN32
    _setmode(_fileno(stdin), _O_BINARY);
    _setmode(_fileno(stdout), _O_BINARY);
#endif
    llama_backend_init();
    auto params = llama_model_default_params();
    params.n_gpu_layers = 0;
    // Read mapped weights directly instead of repacking them into private RAM.
    params.use_extra_bufts = false;
    auto* model = llama_model_load_from_file(path.c_str(), params);
    if (!model) return 2;
    llama_context* ctx = nullptr;
    llama_batch_ext* batch = nullptr;
    auto* sampler = llama_sampler_chain_init(llama_sampler_chain_default_params());
    if (!sampler) return 4;
    llama_sampler_chain_add(sampler, llama_sampler_init_greedy());
    uint32_t size;
    while (fread(&size, sizeof(size), 1, stdin) == 1) {
        if (!size || size > kMaxBytes) return 5;
        std::string request(size, '\0'), answer;
        if (fread(request.data(), 1, size, stdin) != size) return 6;
        bool ok = generate(model, ctx, batch, sampler, request, answer);
        uint32_t length = ok ? uint32_t(answer.size()) : 0;
        if (fwrite(&length, sizeof(length), 1, stdout) != 1 ||
            fwrite(answer.data(), 1, length, stdout) != length || fflush(stdout)) return 7;
    }
    if (batch) llama_batch_ext_free(batch);
    llama_sampler_free(sampler);
    if (ctx) llama_free(ctx);
    llama_model_free(model);
    llama_backend_free();
    return 0;
}
