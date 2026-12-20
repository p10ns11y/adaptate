#ifndef ADAPTATE_HPP
#define ADAPTATE_HPP

#include "adaptate.h"

#include <cstddef>
#include <cstdint>
#include <optional>
#include <span>
#include <string>
#include <string_view>
#include <utility>
#include <variant>
#include <vector>

#if defined(__cpp_lib_expected) && __cpp_lib_expected >= 202202L
  #include <expected>
#endif

namespace adaptate {

enum class Status : int {
    Ok = ADAPTATE_OK,
    NullPtr = ADAPTATE_ERR_NULL_PTR,
    InvalidUtf8 = ADAPTATE_ERR_INVALID_UTF8,
    TruncatedUtf8 = ADAPTATE_ERR_TRUNCATED_UTF8,
    InvalidJson = ADAPTATE_ERR_INVALID_JSON,
    TruncatedJson = ADAPTATE_ERR_TRUNCATED_JSON,
    BufferTooSmall = ADAPTATE_ERR_BUFFER_TOO_SMALL,
    OutputTooLarge = ADAPTATE_ERR_OUTPUT_TOO_LARGE,
    MissingDigest = ADAPTATE_ERR_MISSING_DIGEST,
    InvalidDigest = ADAPTATE_ERR_INVALID_DIGEST,
    InvalidManifest = ADAPTATE_ERR_INVALID_MANIFEST,
    HashMismatch = ADAPTATE_ERR_HASH_MISMATCH,
    SizeMismatch = ADAPTATE_ERR_SIZE_MISMATCH,
    SizeBelowMin = ADAPTATE_ERR_SIZE_BELOW_MIN,
    SizeAboveMax = ADAPTATE_ERR_SIZE_ABOVE_MAX,
    MimeMismatch = ADAPTATE_ERR_MIME_MISMATCH,
    FilenameMismatch = ADAPTATE_ERR_FILENAME_MISMATCH,
    OutOfRange = ADAPTATE_ERR_OUT_OF_RANGE,
    Panic = ADAPTATE_ERR_PANIC,
};

#if defined(__cpp_lib_expected) && __cpp_lib_expected >= 202202L
template <typename T>
using Result = std::expected<T, Status>;

inline std::unexpected<Status> make_error(Status s) { return std::unexpected(s); }
#else
template <typename T>
class Result {
public:
    Result(T value) : storage_(std::move(value)) {}
    struct Unexpected {
        Status status;
    };
    Result(Unexpected err) : storage_(err.status) {}

    [[nodiscard]] bool has_value() const noexcept { return std::holds_alternative<T>(storage_); }
    explicit operator bool() const noexcept { return has_value(); }

    T& value() & { return std::get<T>(storage_); }
    const T& value() const& { return std::get<T>(storage_); }
    T&& value() && { return std::get<T>(std::move(storage_)); }

    [[nodiscard]] Status error() const { return std::get<Status>(storage_); }

private:
    std::variant<T, Status> storage_;
};

template <typename T>
inline typename Result<T>::Unexpected make_error(Status s) {
    return typename Result<T>::Unexpected{s};
}
#endif

struct Manifest {
    std::string_view sha256_hex;
    std::optional<uint64_t> min_bytes{};
    std::optional<uint64_t> max_bytes{};
    std::optional<uint64_t> exact_bytes{};
    std::optional<std::string_view> mime{};
    std::optional<std::string_view> filename{};
};

struct Observed {
    std::optional<std::string_view> mime{};
    std::optional<std::string_view> filename{};
};

class Admitted;

inline Result<Admitted> admit(
    std::span<const std::byte> payload,
    const Manifest& manifest,
    const Observed& observed = {}
);

/**
 * Move-only RAII proof handle for bytes that passed every check in adaptate::admit.
 * No public constructor exists, so raw spans cannot reach a sink accepting const Admitted&.
 */
class Admitted {
public:
    Admitted(const Admitted&) = delete;
    Admitted& operator=(const Admitted&) = delete;

    Admitted(Admitted&& other) noexcept : handle_(std::exchange(other.handle_, nullptr)) {}
    Admitted& operator=(Admitted&& other) noexcept {
        if (this != &other) {
            if (handle_ != nullptr) {
                adaptate_admitted_free(handle_);
            }
            handle_ = std::exchange(other.handle_, nullptr);
        }
        return *this;
    }

    ~Admitted() {
        if (handle_ != nullptr) {
            adaptate_admitted_free(handle_);
        }
    }

    [[nodiscard]] std::span<const std::byte> bytes() const noexcept {
        if (handle_ == nullptr) {
            return {};
        }
        return {
            reinterpret_cast<const std::byte*>(adaptate_admitted_data(handle_)),
            adaptate_admitted_len(handle_),
        };
    }

    [[nodiscard]] std::string sha256_hex() const {
        std::string out(64, '\0');
        if (handle_ != nullptr) {
            auto st = adaptate_admitted_sha256_hex(
                handle_, reinterpret_cast<uint8_t*>(out.data()), out.size()
            );
            if (st != ADAPTATE_OK) {
                out.clear();
            }
        }
        return out;
    }

private:
    explicit Admitted(adaptate_admitted_t* handle) noexcept : handle_(handle) {}

    friend Result<Admitted> admit(
        std::span<const std::byte> payload,
        const Manifest& manifest,
        const Observed& observed
    );

    adaptate_admitted_t* handle_{nullptr};
};

inline Result<Admitted> admit(
    std::span<const std::byte> payload,
    const Manifest& manifest,
    const Observed& observed
) {
    adaptate_manifest_t raw_manifest{};
    raw_manifest.sha256_hex = manifest.sha256_hex.data();
    raw_manifest.sha256_hex_len = manifest.sha256_hex.size();
    raw_manifest.has_min_bytes = manifest.min_bytes.has_value();
    raw_manifest.min_bytes = manifest.min_bytes.value_or(0);
    raw_manifest.has_max_bytes = manifest.max_bytes.has_value();
    raw_manifest.max_bytes = manifest.max_bytes.value_or(0);
    raw_manifest.has_exact_bytes = manifest.exact_bytes.has_value();
    raw_manifest.exact_bytes = manifest.exact_bytes.value_or(0);
    if (manifest.mime.has_value()) {
        raw_manifest.mime = manifest.mime->data();
        raw_manifest.mime_len = manifest.mime->size();
    }
    if (manifest.filename.has_value()) {
        raw_manifest.filename = manifest.filename->data();
        raw_manifest.filename_len = manifest.filename->size();
    }

    adaptate_observed_t raw_observed{};
    if (observed.mime.has_value()) {
        raw_observed.mime = observed.mime->data();
        raw_observed.mime_len = observed.mime->size();
    }
    if (observed.filename.has_value()) {
        raw_observed.filename = observed.filename->data();
        raw_observed.filename_len = observed.filename->size();
    }

    adaptate_admitted_t* handle = nullptr;
    adaptate_status_t st = adaptate_admit(
        reinterpret_cast<const uint8_t*>(payload.data()),
        payload.size(),
        &raw_manifest,
        &raw_observed,
        &handle
    );
    if (st != ADAPTATE_OK) {
#if defined(__cpp_lib_expected) && __cpp_lib_expected >= 202202L
        return std::unexpected(static_cast<Status>(st));
#else
        return make_error<Admitted>(static_cast<Status>(st));
#endif
    }
    return Admitted(handle);
}

using PathSegment = std::variant<std::string_view, size_t>;

struct StepInfo {
    bool has_value{false};
    bool complete{false};
    bool tail_open{false};
    Status error{Status::Ok};
    size_t open_path_len{0};
};

class PartialFeed {
public:
    explicit PartialFeed(size_t max_depth = 0) : handle_(adaptate_partial_feed_new(max_depth)) {}

    PartialFeed(const PartialFeed&) = delete;
    PartialFeed& operator=(const PartialFeed&) = delete;

    PartialFeed(PartialFeed&& other) noexcept : handle_(std::exchange(other.handle_, nullptr)) {}
    PartialFeed& operator=(PartialFeed&& other) noexcept {
        if (this != &other) {
            if (handle_ != nullptr) {
                adaptate_partial_feed_free(handle_);
            }
            handle_ = std::exchange(other.handle_, nullptr);
        }
        return *this;
    }

    ~PartialFeed() {
        if (handle_ != nullptr) {
            adaptate_partial_feed_free(handle_);
        }
    }

    [[nodiscard]] StepInfo push(std::span<const std::byte> chunk) {
        adaptate_step_info_t raw{};
        adaptate_status_t st = adaptate_partial_feed_push(
            handle_, reinterpret_cast<const uint8_t*>(chunk.data()), chunk.size(), &raw
        );
        return to_step_info(raw, st);
    }

    [[nodiscard]] StepInfo push(std::string_view text) {
        return push(std::as_bytes(std::span(text.data(), text.size())));
    }

    [[nodiscard]] StepInfo finish() {
        adaptate_step_info_t raw{};
        adaptate_status_t st = adaptate_partial_feed_finish(handle_, &raw);
        return to_step_info(raw, st);
    }

    [[nodiscard]] std::vector<PathSegment> open_path(size_t len) const {
        std::vector<PathSegment> out;
        out.reserve(len);
        for (size_t i = 0; i < len; ++i) {
            adaptate_path_segment_t seg{};
            if (adaptate_partial_feed_open_path_at(handle_, i, &seg) != ADAPTATE_OK) {
                break;
            }
            if (seg.kind == ADAPTATE_PATH_KEY) {
                out.emplace_back(std::string_view(seg.key_ptr, seg.key_len));
            } else {
                out.emplace_back(seg.index);
            }
        }
        return out;
    }

    [[nodiscard]] bool is_settled(std::span<const PathSegment> path) const {
        std::vector<adaptate_path_segment_t> raw;
        raw.reserve(path.size());
        for (const auto& seg : path) {
            adaptate_path_segment_t item{};
            if (const auto* key = std::get_if<std::string_view>(&seg)) {
                item.kind = ADAPTATE_PATH_KEY;
                item.key_ptr = key->data();
                item.key_len = key->size();
            } else {
                item.kind = ADAPTATE_PATH_INDEX;
                item.index = std::get<size_t>(seg);
            }
            raw.push_back(item);
        }
        bool settled = false;
        adaptate_status_t st =
            adaptate_partial_feed_is_settled(handle_, raw.data(), raw.size(), &settled);
        return st == ADAPTATE_OK && settled;
    }

    [[nodiscard]] Result<std::string> value_json() {
        size_t needed = 0;
        adaptate_status_t probe = adaptate_partial_feed_value_json(handle_, nullptr, 0, &needed);
        if (probe != ADAPTATE_ERR_BUFFER_TOO_SMALL && probe != ADAPTATE_OK) {
#if defined(__cpp_lib_expected) && __cpp_lib_expected >= 202202L
            return std::unexpected(static_cast<Status>(probe));
#else
            return make_error<std::string>(static_cast<Status>(probe));
#endif
        }
        std::string out(needed, '\0');
        adaptate_status_t st = adaptate_partial_feed_value_json(
            handle_, reinterpret_cast<uint8_t*>(out.data()), out.size(), &needed
        );
        if (st != ADAPTATE_OK) {
#if defined(__cpp_lib_expected) && __cpp_lib_expected >= 202202L
            return std::unexpected(static_cast<Status>(st));
#else
            return make_error<std::string>(static_cast<Status>(st));
#endif
        }
        out.resize(needed);
        return out;
    }

private:
    static StepInfo to_step_info(const adaptate_step_info_t& raw, adaptate_status_t st) {
        return StepInfo{
            raw.has_value,
            raw.complete,
            raw.tail_open,
            static_cast<Status>(st != ADAPTATE_OK ? st : raw.error),
            raw.open_path_len,
        };
    }

    adaptate_partial_feed_t* handle_{nullptr};
};

} // namespace adaptate

#endif // ADAPTATE_HPP
