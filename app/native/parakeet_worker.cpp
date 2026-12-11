// Vozbit local PCM worker. The model and decoder are unchanged; only their lifetime changes.
// Protocol: little-endian uint32 sample count, followed by signed 16-bit mono PCM at 16 kHz.
// stdout contains one JSON line per request; EOF closes the worker. No socket or microphone.
#include "model.hpp"
#include "silero_vad.hpp"
#include "transcription_json.hpp"
#include "ggml_graph.hpp"
#include <chrono>
#include <cmath>
#include <cstdio>
#include <cstdlib>
#include <cstdint>
#include <iostream>
#include <vector>
#ifdef _WIN32
#include <fcntl.h>
#include <io.h>
#endif

int main(int argc, char** argv) {
    if (argc != 4) return 2;
#ifdef _WIN32
    _setmode(_fileno(stdin), _O_BINARY);
#endif
    pk::set_num_threads(std::max(1, std::min(4, std::atoi(argv[3]))));
    auto model = pk::Model::load(argv[1]);
    std::string error;
    auto vad = pk::SileroVad::load(argv[2], &error);
    if (!model || !vad) return 3;
    const auto opts = pk::default_segmenter_opts(pk::VadKind::kSilero);
    const pk::Model::VadProbabilityFn detect = [&](const std::vector<float>& pcm) {
        auto result = vad->probabilities(pcm.data(), pcm.size(), 16000);
        if (result.empty() && !pcm.empty()) throw std::runtime_error("Silero VAD failed");
        return result;
    };
    std::cout << "{\"ready\":true,\"protocol\":1}" << std::endl;
    uint32_t count;
    while (std::cin.read(reinterpret_cast<char*>(&count), sizeof(count))) {
        if (count == 0 || count > 16000 * 125) return 4;
        std::vector<int16_t> input(count);
        if (!std::cin.read(reinterpret_cast<char*>(input.data()), count * sizeof(int16_t))) return 5;
        std::vector<float> pcm(count);
        for (size_t i = 0; i < count; ++i) pcm[i] = float(input[i]) / 32768.0f;
        try {
            const auto begin = std::chrono::steady_clock::now();
            auto tr = model->transcribe_pcm_vad_with_timestamps(pcm, 16000,
                pk::Decoder::kDefault, "", opts, &detect);
            const auto& cfg = model->config();
            const float frame = float(cfg.hop_length * cfg.subsampling_factor) / float(cfg.sample_rate);
            std::string json = pk::transcription_to_json(tr, frame);
            json.pop_back();
            const auto ms = std::chrono::duration_cast<std::chrono::milliseconds>(
                std::chrono::steady_clock::now() - begin).count();
            std::cout << json << ",\"engine_ms\":" << ms << "}" << std::endl;
        } catch (const std::exception& e) {
            std::string json = "{\"error\":";
            pk::append_json_string(json, e.what());
            std::cout << json << "}" << std::endl;
        }
    }
    return 0;
}
