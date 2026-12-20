#include "adaptate.hpp"

#include <array>
#include <cassert>
#include <cstdio>
#include <string>
#include <string_view>
#include <type_traits>
#include <vector>

static_assert(!std::is_constructible_v<adaptate::Admitted, const uint8_t*, size_t>);
static_assert(!std::is_constructible_v<adaptate::Admitted, adaptate_admitted_t*>);
static_assert(!std::is_copy_constructible_v<adaptate::Admitted>);
static_assert(!std::is_copy_assignable_v<adaptate::Admitted>);
static_assert(std::is_move_constructible_v<adaptate::Admitted>);

static void sink_accept(const adaptate::Admitted& admitted, std::string_view expected) {
    auto bytes = admitted.bytes();
    assert(bytes.size() == expected.size());
    std::string_view view(reinterpret_cast<const char*>(bytes.data()), bytes.size());
    assert(view == expected);
}

int main() {
    constexpr std::string_view payload = "synthetic-payload";
    std::array<uint8_t, 64> hex{};
    assert(adaptate_sha256_hex(
               reinterpret_cast<const uint8_t*>(payload.data()),
               payload.size(),
               hex.data(),
               hex.size()
           ) == ADAPTATE_OK);
    std::string_view digest(reinterpret_cast<const char*>(hex.data()), hex.size());

    auto ok = adaptate::admit(
        std::as_bytes(std::span(payload.data(), payload.size())),
        adaptate::Manifest{
            .sha256_hex = digest,
            .exact_bytes = payload.size(),
            .mime = "application/json",
        },
        adaptate::Observed{
            .mime = " Application/JSON ",
        }
    );
    assert(ok.has_value());
    assert(ok.value().sha256_hex() == digest);
    sink_accept(ok.value(), payload);

    auto rejected = adaptate::admit(
        std::as_bytes(std::span(payload.data(), payload.size())),
        adaptate::Manifest{.sha256_hex = ""}
    );
    assert(!rejected.has_value());
    assert(rejected.error() == adaptate::Status::MissingDigest);

    adaptate::PartialFeed feed;
    auto step1 = feed.push(R"({"comments":["c1","c)");
    assert(step1.error == adaptate::Status::Ok);
    assert(step1.has_value);
    assert(!step1.complete);
    assert(step1.tail_open);
    assert(step1.open_path_len == 2);

    auto open_path = feed.open_path(step1.open_path_len);
    assert(open_path.size() == 2);
    assert(std::get<std::string_view>(open_path[0]) == "comments");
    assert(std::get<size_t>(open_path[1]) == 1);

    std::vector<adaptate::PathSegment> settled_path = {std::string_view("comments"), size_t{0}};
    std::vector<adaptate::PathSegment> open_target = {std::string_view("comments"), size_t{1}};
    assert(feed.is_settled(settled_path));
    assert(!feed.is_settled(open_target));

    auto json1 = feed.value_json();
    assert(json1.has_value());
    assert(json1.value() == R"({"comments":["c1","c"]})");

    auto step2 = feed.push(R"(2"]})");
    assert(step2.complete);
    assert(!step2.tail_open);
    assert(feed.is_settled(open_target));

    std::puts("adaptate C++20 smoke tests passed");
    return 0;
}
