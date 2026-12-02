// Tests of veil_parallel_fetch.h, the part of Veil's changes to the wallet
// library that decides which node fetches which blocks. Sources here are
// made up: each answers after a delay it is told, with what it is told to
// answer. Nothing goes to any network.
//
// Built and run by native/check.sh at the offline level:
//   g++ -std=c++17 -pthread -I native/wallet_lib/src parallel_fetch_test.cpp

#include "veil_parallel_fetch.h"

#include <atomic>
#include <chrono>
#include <cstdio>
#include <cstdlib>
#include <functional>
#include <map>
#include <memory>
#include <mutex>
#include <set>
#include <string>
#include <thread>
#include <vector>

namespace
{

using namespace std::chrono_literals;
using clock_type = std::chrono::steady_clock;

struct chunk
{
  uint64_t number = 0;
  std::size_t from = 0;
};

using fetch = veil::parallel_fetch<chunk>;
using result = veil::fetch_result<chunk>;
using verdict = veil::fetch_verdict;

// What a source answers for one chunk.
struct answer
{
  std::chrono::milliseconds delay{5};
  verdict what = verdict::good;
  bool differs = false;
  uint64_t bytes = 1000;
};

// Everything the made-up sources did.
struct world
{
  std::mutex mutex;
  // Source by source, the chunks it was asked for, in order.
  std::map<std::size_t, std::vector<uint64_t>> asked;
  std::atomic<int> opened{0};
  std::atomic<int> live{0};
  std::atomic<int> live_helpers{0};
  std::atomic<int> most_live_helpers{0};
  // Source and chunk to what is answered; set before the fetch starts.
  std::function<answer(std::size_t source, uint64_t chunk)> answers =
    [](std::size_t, uint64_t) { return answer(); };
  // Which sources may not be opened.
  std::set<std::size_t> cannot_open;

  std::size_t times_asked(std::size_t source)
  {
    std::lock_guard<std::mutex> lock(mutex);
    return asked[source].size();
  }
};

class made_up_source : public fetch::source
{
public:
  made_up_source(std::shared_ptr<world> w, std::size_t which) : m_world(std::move(w)), m_which(which)
  {
    ++m_world->opened;
    ++m_world->live;
    if (m_which != 0)
    {
      const int now = ++m_world->live_helpers;
      int most = m_world->most_live_helpers.load();
      while (now > most && !m_world->most_live_helpers.compare_exchange_weak(most, now))
      {
      }
    }
  }

  ~made_up_source() override
  {
    --m_world->live;
    if (m_which != 0)
      --m_world->live_helpers;
  }

  result fetch(uint64_t number) override
  {
    {
      std::lock_guard<std::mutex> lock(m_world->mutex);
      m_world->asked[m_which].push_back(number);
    }
    const answer a = m_world->answers(m_which, number);
    std::this_thread::sleep_for(a.delay);
    result r;
    r.verdict = a.what;
    r.bytes = a.bytes;
    r.differs = a.differs;
    if (a.what == verdict::good || a.what == verdict::uncheckable)
      r.chunk = std::make_shared<chunk>(chunk{number, m_which});
    return r;
  }

private:
  std::shared_ptr<world> m_world;
  std::size_t m_which;
};

fetch::open_fn opener(const std::shared_ptr<world> &w)
{
  return [w](std::size_t which) -> std::unique_ptr<fetch::source> {
    if (w->cannot_open.count(which))
      return nullptr;
    return std::unique_ptr<fetch::source>(new made_up_source(w, which));
  };
}

fetch::link_fn always_linked()
{
  return [](const chunk &, bool) { return veil::link_verdict::linked; };
}

veil::fetch_settings quick(std::size_t at_once = 3)
{
  veil::fetch_settings settings;
  settings.at_once = at_once;
  settings.look_every = 2ms;
  settings.hedge_at_least = 50ms;
  settings.hold_at_most = 2000ms;
  return settings;
}

bool never() { return false; }

int failures = 0;
int checks = 0;

#define CHECK(condition)                                                                 \
  do                                                                                     \
  {                                                                                      \
    ++checks;                                                                            \
    if (!(condition))                                                                    \
    {                                                                                    \
      ++failures;                                                                        \
      std::fprintf(stderr, "  failed at line %d: %s\n", __LINE__, #condition);           \
    }                                                                                    \
  } while (0)

// Takes chunks `from` to `to` (not included) and returns them; stops at the
// first that is not a chunk.
std::vector<chunk> take_all(fetch &f, uint64_t from, uint64_t to, fetch::taken_kind *ended = nullptr)
{
  std::vector<chunk> got;
  for (uint64_t number = from; number < to; ++number)
  {
    fetch::taken t = f.take(number, never);
    if (t.kind != fetch::taken_kind::chunk)
    {
      if (ended)
        *ended = t.kind;
      return got;
    }
    got.push_back(*t.chunk);
  }
  if (ended)
    *ended = fetch::taken_kind::chunk;
  return got;
}

// Waits until every made-up source has been closed again, for at most a
// second.
void wait_until_closed(const std::shared_ptr<world> &w)
{
  const auto until = clock_type::now() + 2s;
  while (w->live.load() != 0 && clock_type::now() < until)
    std::this_thread::sleep_for(5ms);
}

void every_chunk_comes_once_and_in_order_and_the_work_is_shared()
{
  auto w = std::make_shared<world>();
  std::vector<chunk> got;
  {
    fetch f(3, 60, opener(w), always_linked(), quick());
    got = take_all(f, 0, 60);
  }
  CHECK(got.size() == 60);
  std::set<std::size_t> from;
  for (std::size_t i = 0; i < got.size(); ++i)
  {
    CHECK(got[i].number == i);
    from.insert(got[i].from);
  }
  CHECK(from.size() == 4);
  wait_until_closed(w);
  CHECK(w->live.load() == 0);
}

void a_faster_source_fetches_more()
{
  auto w = std::make_shared<world>();
  w->answers = [](std::size_t source, uint64_t) {
    answer a;
    a.delay = source == 1 ? 3ms : 15ms;
    return a;
  };
  {
    fetch f(2, 80, opener(w), always_linked(), quick(2));
    CHECK(take_all(f, 0, 80).size() == 80);
  }
  CHECK(w->times_asked(1) > 2 * w->times_asked(2));
  wait_until_closed(w);
}

void only_at_once_helpers_work_while_none_is_left()
{
  auto w = std::make_shared<world>();
  std::vector<std::size_t> used;
  {
    fetch f(6, 40, opener(w), always_linked(), quick(2));
    CHECK(take_all(f, 0, 40).size() == 40);
    used = f.helpers_used();
  }
  CHECK((used == std::vector<std::size_t>{1, 2}));
  CHECK(w->most_live_helpers.load() == 2);
  wait_until_closed(w);
}

void a_slow_helper_is_left_after_two_chunks_and_the_next_takes_its_place()
{
  auto w = std::make_shared<world>();
  w->answers = [](std::size_t source, uint64_t) {
    answer a;
    a.delay = source == 2 ? 120ms : 4ms;
    return a;
  };
  std::vector<std::size_t> used, wrong;
  {
    fetch f(5, 120, opener(w), always_linked(), quick(2));
    CHECK(take_all(f, 0, 120).size() == 120);
    used = f.helpers_used();
    wrong = f.wrong_helpers();
  }
  // Helper 2 is judged after its second chunk; a hedge may have kept it
  // from finishing the second, never let it go on to a fourth.
  CHECK(w->times_asked(2) >= 1 && w->times_asked(2) <= 3);
  CHECK((used == std::vector<std::size_t>{1, 2, 3}));
  CHECK(wrong.empty());
  wait_until_closed(w);
}

void a_helper_that_fails_is_left_and_replaced_and_its_chunk_comes_from_another()
{
  auto w = std::make_shared<world>();
  std::atomic<bool> failed_once{false};
  std::atomic<uint64_t> failed_chunk{0};
  w->answers = [&](std::size_t source, uint64_t number) {
    answer a;
    if (source == 1 && !failed_once.exchange(true))
    {
      a.what = verdict::failed;
      failed_chunk = number;
    }
    return a;
  };
  std::vector<chunk> got;
  std::vector<std::size_t> used, wrong;
  {
    fetch f(4, 30, opener(w), always_linked(), quick(2));
    got = take_all(f, 0, 30);
    used = f.helpers_used();
    wrong = f.wrong_helpers();
  }
  CHECK(got.size() == 30);
  CHECK(w->times_asked(1) == 1);
  CHECK(got[failed_chunk].from != 1);
  CHECK((used == std::vector<std::size_t>{1, 2, 3}));
  CHECK(wrong.empty());
  wait_until_closed(w);
}

void a_helper_that_sends_something_wrong_is_never_asked_again()
{
  auto w = std::make_shared<world>();
  std::atomic<uint64_t> wrong_chunk{~uint64_t(0)};
  w->answers = [&](std::size_t source, uint64_t number) {
    answer a;
    if (source == 1 && w->times_asked(1) == 2)
    {
      a.what = verdict::wrong;
      wrong_chunk = number;
    }
    return a;
  };
  std::vector<chunk> got;
  std::vector<std::size_t> wrong;
  {
    fetch f(3, 40, opener(w), always_linked(), quick(2));
    got = take_all(f, 0, 40);
    wrong = f.wrong_helpers();
  }
  CHECK(got.size() == 40);
  CHECK(w->times_asked(1) == 2);
  CHECK((wrong == std::vector<std::size_t>{1}));
  CHECK(wrong_chunk < 40 && got[wrong_chunk].from != 1);
  wait_until_closed(w);
}

void two_helpers_on_another_chain_make_the_main_node_suspect_and_neither_is_wrong()
{
  auto w = std::make_shared<world>();
  w->answers = [](std::size_t source, uint64_t) {
    answer a;
    if (source != 0)
    {
      a.what = verdict::wrong;
      a.differs = true;
    }
    return a;
  };
  fetch::taken_kind ended = fetch::taken_kind::chunk;
  std::vector<chunk> got;
  std::vector<std::size_t> wrong;
  {
    fetch f(4, 40, opener(w), always_linked(), quick(2));
    got = take_all(f, 0, 40, &ended);
    wrong = f.wrong_helpers();
  }
  CHECK(ended == fetch::taken_kind::main_suspect);
  // Each helper found the other chain in a chunk of its own, at a height
  // of its own; and nothing of the main node's was handed out meanwhile.
  CHECK(got.empty());
  CHECK(wrong.empty());
  wait_until_closed(w);
}

void one_helper_on_another_chain_is_wrong_and_the_others_carry_on()
{
  auto w = std::make_shared<world>();
  w->answers = [](std::size_t source, uint64_t) {
    answer a;
    if (source == 1)
    {
      a.what = verdict::wrong;
      a.differs = true;
    }
    return a;
  };
  std::vector<chunk> got;
  std::vector<std::size_t> wrong;
  fetch::taken_kind ended = fetch::taken_kind::stopped;
  {
    fetch f(4, 30, opener(w), always_linked(), quick(2));
    got = take_all(f, 0, 30, &ended);
    wrong = f.wrong_helpers();
  }
  CHECK(ended == fetch::taken_kind::chunk);
  CHECK(got.size() == 30);
  CHECK((wrong == std::vector<std::size_t>{1}));
  for (const chunk &c : got)
    CHECK(c.from != 1);
  wait_until_closed(w);
}

void the_main_nodes_chunks_wait_while_the_only_helper_heard_is_on_another_chain()
{
  auto w = std::make_shared<world>();
  w->answers = [](std::size_t source, uint64_t) {
    answer a;
    if (source == 0)
    {
      a.delay = 20ms;
    }
    else if (source == 1)
    {
      a.what = verdict::wrong;
      a.differs = true;
      a.delay = 1ms;
    }
    else
    {
      a.delay = 400ms;
    }
    return a;
  };
  std::chrono::steady_clock::duration took{};
  fetch::taken t;
  {
    fetch f(3, 10, opener(w), always_linked(), quick(2));
    const auto began = clock_type::now();
    t = f.take(0, never);
    took = clock_type::now() - began;
  }
  CHECK(t.kind == fetch::taken_kind::chunk);
  // Not before helper 2 has shown the main node's chain to be its own.
  CHECK(took >= 300ms);
  wait_until_closed(w);
}

void the_main_nodes_chunks_wait_for_a_helper_to_find_its_chain_their_own()
{
  auto w = std::make_shared<world>();
  w->answers = [](std::size_t source, uint64_t) {
    answer a;
    a.delay = source == 0 ? 1ms : 300ms;
    return a;
  };
  std::chrono::steady_clock::duration took{};
  fetch::taken t;
  {
    fetch f(2, 10, opener(w), always_linked(), quick(2));
    const auto began = clock_type::now();
    t = f.take(0, never);
    took = clock_type::now() - began;
  }
  CHECK(t.kind == fetch::taken_kind::chunk);
  CHECK(took >= 250ms);
  wait_until_closed(w);
}

void the_main_nodes_chunks_wait_no_longer_than_they_may()
{
  auto w = std::make_shared<world>();
  w->answers = [](std::size_t source, uint64_t) {
    answer a;
    a.delay = source == 0 ? 1ms : 5000ms;
    return a;
  };
  std::chrono::steady_clock::duration took{};
  fetch::taken t;
  {
    veil::fetch_settings settings = quick(2);
    settings.hold_at_most = 200ms;
    fetch f(2, 10, opener(w), always_linked(), settings);
    const auto began = clock_type::now();
    t = f.take(0, never);
    took = clock_type::now() - began;
  }
  CHECK(t.kind == fetch::taken_kind::chunk);
  CHECK(took >= 150ms && took < 2000ms);
  const auto until = clock_type::now() + 7s;
  while (w->live.load() != 0 && clock_type::now() < until)
    std::this_thread::sleep_for(10ms);
  CHECK(w->live.load() == 0);
}

void the_main_nodes_chunks_go_out_when_no_helper_is_left_to_settle_it()
{
  auto w = std::make_shared<world>();
  w->answers = [](std::size_t source, uint64_t) {
    answer a;
    if (source == 1)
    {
      a.what = verdict::wrong;
      a.differs = true;
    }
    return a;
  };
  std::vector<chunk> got;
  std::vector<std::size_t> wrong;
  {
    fetch f(1, 10, opener(w), always_linked(), quick(1));
    got = take_all(f, 0, 10);
    wrong = f.wrong_helpers();
  }
  CHECK(got.size() == 10);
  CHECK((wrong == std::vector<std::size_t>{1}));
  wait_until_closed(w);
}

void a_main_node_that_fails_ends_it_for_the_wallet_to_go_on_alone()
{
  auto w = std::make_shared<world>();
  w->answers = [&](std::size_t source, uint64_t) {
    answer a;
    a.delay = 10ms;
    if (source == 0 && w->times_asked(0) == 3)
      a.what = verdict::failed;
    return a;
  };
  fetch::taken_kind ended = fetch::taken_kind::chunk;
  std::vector<chunk> got;
  {
    fetch f(2, 1000, opener(w), always_linked(), quick(2));
    got = take_all(f, 0, 1000, &ended);
  }
  CHECK(ended == fetch::taken_kind::fallback);
  CHECK(got.size() < 1000);
  wait_until_closed(w);
}

void a_main_node_that_cannot_be_opened_ends_it_at_once()
{
  auto w = std::make_shared<world>();
  w->cannot_open = {0};
  fetch::taken_kind ended = fetch::taken_kind::chunk;
  {
    fetch f(2, 10, opener(w), always_linked(), quick(2));
    take_all(f, 0, 10, &ended);
  }
  CHECK(ended == fetch::taken_kind::fallback);
  wait_until_closed(w);
}

void a_helper_that_cannot_be_opened_is_replaced()
{
  auto w = std::make_shared<world>();
  w->cannot_open = {1};
  std::vector<std::size_t> used;
  {
    fetch f(3, 20, opener(w), always_linked(), quick(1));
    CHECK(take_all(f, 0, 20).size() == 20);
    used = f.helpers_used();
  }
  CHECK((used == std::vector<std::size_t>{1, 2}));
  CHECK(w->times_asked(2) > 0);
  wait_until_closed(w);
}

void a_chunk_a_helper_cannot_have_checked_comes_from_the_main_node()
{
  auto w = std::make_shared<world>();
  w->answers = [](std::size_t source, uint64_t number) {
    answer a;
    if (number == 5)
      a.what = verdict::uncheckable;
    if (source == 0)
      a.delay = 20ms;
    return a;
  };
  std::vector<chunk> got;
  {
    fetch f(3, 12, opener(w), always_linked(), quick(3));
    got = take_all(f, 0, 12);
  }
  CHECK(got.size() == 12);
  CHECK(got.size() > 5 && got[5].from == 0);
  wait_until_closed(w);
}

void a_chunk_that_does_not_follow_on_is_wrong_and_comes_from_another()
{
  auto w = std::make_shared<world>();
  w->answers = [](std::size_t source, uint64_t) {
    answer a;
    a.delay = source == 0 ? 300ms : 5ms;
    return a;
  };
  std::atomic<bool> refused{false};
  std::atomic<std::size_t> refused_from{0};
  fetch::link_fn link = [&](const chunk &c, bool from_main) {
    if (c.number == 4 && !from_main && !refused.exchange(true))
    {
      refused_from = c.from;
      return veil::link_verdict::wrong;
    }
    return veil::link_verdict::linked;
  };
  std::vector<chunk> got;
  std::vector<std::size_t> wrong;
  {
    fetch f(4, 12, opener(w), link, quick(3));
    got = take_all(f, 0, 12);
    wrong = f.wrong_helpers();
  }
  CHECK(got.size() == 12);
  CHECK(refused.load());
  CHECK((wrong == std::vector<std::size_t>{refused_from.load()}));
  CHECK(got.size() > 4 && got[4].from != refused_from.load());
  wait_until_closed(w);
}

void a_chunk_whose_link_cannot_be_told_comes_from_the_main_node()
{
  auto w = std::make_shared<world>();
  w->answers = [](std::size_t source, uint64_t) {
    answer a;
    a.delay = source == 0 ? 30ms : 5ms;
    return a;
  };
  fetch::link_fn link = [](const chunk &c, bool from_main) {
    if (c.number == 3 && !from_main)
      return veil::link_verdict::unlinkable;
    return veil::link_verdict::linked;
  };
  std::vector<chunk> got;
  std::vector<std::size_t> wrong;
  {
    fetch f(3, 8, opener(w), link, quick(3));
    got = take_all(f, 0, 8);
    wrong = f.wrong_helpers();
  }
  CHECK(got.size() == 8);
  CHECK(got.size() > 3 && got[3].from == 0);
  CHECK(wrong.empty());
  wait_until_closed(w);
}

void a_stop_is_heard_while_waiting_and_nothing_waits_for_the_sources()
{
  auto w = std::make_shared<world>();
  w->answers = [](std::size_t, uint64_t) {
    answer a;
    a.delay = 600ms;
    return a;
  };
  const auto began = clock_type::now();
  fetch::taken t;
  {
    fetch f(3, 10, opener(w), always_linked(), quick(3));
    t = f.take(0, [&]() { return clock_type::now() - began > 50ms; });
  }
  const auto took = clock_type::now() - began;
  CHECK(t.kind == fetch::taken_kind::stopped);
  CHECK(took < 300ms);
  // The sources finish their fetch on their own and are closed after it.
  wait_until_closed(w);
  CHECK(w->live.load() == 0);
}

void a_chunk_that_is_late_is_fetched_once_more_by_a_source_with_nothing_to_do()
{
  auto w = std::make_shared<world>();
  std::atomic<bool> slow_once{false};
  w->answers = [&](std::size_t, uint64_t number) {
    answer a;
    if (number == 6 && !slow_once.exchange(true))
      a.delay = 5000ms;
    return a;
  };
  std::chrono::steady_clock::duration took{};
  std::vector<chunk> got;
  {
    fetch f(3, 20, opener(w), always_linked(), quick(3));
    got = take_all(f, 0, 6);
    const auto began = clock_type::now();
    fetch::taken t = f.take(6, never);
    took = clock_type::now() - began;
    CHECK(t.kind == fetch::taken_kind::chunk);
    if (t.chunk)
      got.push_back(*t.chunk);
    std::vector<chunk> rest = take_all(f, 7, 20);
    got.insert(got.end(), rest.begin(), rest.end());
  }
  CHECK(got.size() == 20);
  CHECK(took < 2000ms);
  // The source with the slow copy is closed once that copy has come.
  const auto until = clock_type::now() + 7s;
  while (w->live.load() != 0 && clock_type::now() < until)
    std::this_thread::sleep_for(10ms);
  CHECK(w->live.load() == 0);
}

void sources_run_ahead_of_the_wallet_by_the_window_at_most()
{
  auto w = std::make_shared<world>();
  std::atomic<uint64_t> handed_out{0};
  std::atomic<uint64_t> furthest_ahead{0};
  w->answers = [&](std::size_t, uint64_t number) {
    const uint64_t ahead = number + 1 - handed_out.load();
    uint64_t most = furthest_ahead.load();
    while (ahead > most && !furthest_ahead.compare_exchange_weak(most, ahead))
    {
    }
    answer a;
    a.delay = 1ms;
    return a;
  };
  {
    fetch f(3, 40, opener(w), always_linked(), quick(3));
    for (uint64_t number = 0; number < 40; ++number)
    {
      fetch::taken t = f.take(number, never);
      CHECK(t.kind == fetch::taken_kind::chunk);
      handed_out = number + 1;
      std::this_thread::sleep_for(8ms);
    }
  }
  // Four sources, two chunks each. The count of chunks handed out is
  // written here only after `take` has returned, so a source can be seen
  // one further ahead than it is.
  CHECK(furthest_ahead.load() <= 8 + 1);
  CHECK(furthest_ahead.load() >= 4);
  wait_until_closed(w);
}

// With many sources the window stops growing at `window_at_most`, but
// gives every working source a chunk.
void the_window_stops_growing_with_many_sources()
{
  auto w = std::make_shared<world>();
  std::atomic<uint64_t> handed_out{0};
  std::atomic<uint64_t> furthest_ahead{0};
  w->answers = [&](std::size_t, uint64_t number) {
    const uint64_t ahead = number + 1 - handed_out.load();
    uint64_t most = furthest_ahead.load();
    while (ahead > most && !furthest_ahead.compare_exchange_weak(most, ahead))
    {
    }
    answer a;
    a.delay = 1ms;
    return a;
  };
  {
    veil::fetch_settings settings = quick(12);
    settings.window_at_most = 10;
    fetch f(12, 80, opener(w), always_linked(), settings);
    for (uint64_t number = 0; number < 80; ++number)
    {
      fetch::taken t = f.take(number, never);
      CHECK(t.kind == fetch::taken_kind::chunk);
      handed_out = number + 1;
      std::this_thread::sleep_for(4ms);
    }
    // Thirteen sources at work: one chunk each, more than the ten asked
    // for, and fewer than the twenty-six of two each.
    CHECK(f.window() == 13);
  }
  CHECK(furthest_ahead.load() <= 13 + 1);
  CHECK(furthest_ahead.load() >= 10);
  wait_until_closed(w);
}

void more_chunks_can_be_planned_on_the_way()
{
  auto w = std::make_shared<world>();
  std::vector<chunk> got;
  fetch::taken_kind past_the_plan = fetch::taken_kind::chunk;
  {
    fetch f(2, 5, opener(w), always_linked(), quick(2));
    got = take_all(f, 0, 5);
    past_the_plan = f.take(5, never).kind;
    f.extend(12);
    std::vector<chunk> rest = take_all(f, 5, 12);
    got.insert(got.end(), rest.begin(), rest.end());
    CHECK(f.planned() == 12);
    CHECK(f.next() == 12);
  }
  CHECK(past_the_plan == fetch::taken_kind::fallback);
  CHECK(got.size() == 12);
  for (std::size_t i = 0; i < got.size(); ++i)
    CHECK(got[i].number == i);
  wait_until_closed(w);
}

void a_chunk_out_of_turn_is_not_handed_out()
{
  auto w = std::make_shared<world>();
  fetch::taken_kind kind = fetch::taken_kind::chunk;
  {
    fetch f(1, 5, opener(w), always_linked(), quick(1));
    kind = f.take(2, never).kind;
  }
  CHECK(kind == fetch::taken_kind::fallback);
  wait_until_closed(w);
}

void with_no_helpers_the_main_node_fetches_everything()
{
  auto w = std::make_shared<world>();
  std::vector<chunk> got;
  {
    fetch f(0, 10, opener(w), always_linked(), quick(3));
    got = take_all(f, 0, 10);
  }
  CHECK(got.size() == 10);
  for (const chunk &c : got)
    CHECK(c.from == 0);
  wait_until_closed(w);
}

} // namespace

int main()
{
  struct test
  {
    const char *name;
    void (*run)();
  };
  const test tests[] = {
    {"every_chunk_comes_once_and_in_order_and_the_work_is_shared",
     every_chunk_comes_once_and_in_order_and_the_work_is_shared},
    {"a_faster_source_fetches_more", a_faster_source_fetches_more},
    {"only_at_once_helpers_work_while_none_is_left", only_at_once_helpers_work_while_none_is_left},
    {"a_slow_helper_is_left_after_two_chunks_and_the_next_takes_its_place",
     a_slow_helper_is_left_after_two_chunks_and_the_next_takes_its_place},
    {"a_helper_that_fails_is_left_and_replaced_and_its_chunk_comes_from_another",
     a_helper_that_fails_is_left_and_replaced_and_its_chunk_comes_from_another},
    {"a_helper_that_sends_something_wrong_is_never_asked_again",
     a_helper_that_sends_something_wrong_is_never_asked_again},
    {"two_helpers_on_another_chain_make_the_main_node_suspect_and_neither_is_wrong",
     two_helpers_on_another_chain_make_the_main_node_suspect_and_neither_is_wrong},
    {"one_helper_on_another_chain_is_wrong_and_the_others_carry_on",
     one_helper_on_another_chain_is_wrong_and_the_others_carry_on},
    {"the_main_nodes_chunks_wait_while_the_only_helper_heard_is_on_another_chain",
     the_main_nodes_chunks_wait_while_the_only_helper_heard_is_on_another_chain},
    {"the_main_nodes_chunks_wait_for_a_helper_to_find_its_chain_their_own",
     the_main_nodes_chunks_wait_for_a_helper_to_find_its_chain_their_own},
    {"the_main_nodes_chunks_wait_no_longer_than_they_may", the_main_nodes_chunks_wait_no_longer_than_they_may},
    {"the_main_nodes_chunks_go_out_when_no_helper_is_left_to_settle_it",
     the_main_nodes_chunks_go_out_when_no_helper_is_left_to_settle_it},
    {"a_main_node_that_fails_ends_it_for_the_wallet_to_go_on_alone",
     a_main_node_that_fails_ends_it_for_the_wallet_to_go_on_alone},
    {"a_main_node_that_cannot_be_opened_ends_it_at_once", a_main_node_that_cannot_be_opened_ends_it_at_once},
    {"a_helper_that_cannot_be_opened_is_replaced", a_helper_that_cannot_be_opened_is_replaced},
    {"a_chunk_a_helper_cannot_have_checked_comes_from_the_main_node",
     a_chunk_a_helper_cannot_have_checked_comes_from_the_main_node},
    {"a_chunk_that_does_not_follow_on_is_wrong_and_comes_from_another",
     a_chunk_that_does_not_follow_on_is_wrong_and_comes_from_another},
    {"a_chunk_whose_link_cannot_be_told_comes_from_the_main_node",
     a_chunk_whose_link_cannot_be_told_comes_from_the_main_node},
    {"a_stop_is_heard_while_waiting_and_nothing_waits_for_the_sources",
     a_stop_is_heard_while_waiting_and_nothing_waits_for_the_sources},
    {"a_chunk_that_is_late_is_fetched_once_more_by_a_source_with_nothing_to_do",
     a_chunk_that_is_late_is_fetched_once_more_by_a_source_with_nothing_to_do},
    {"sources_run_ahead_of_the_wallet_by_the_window_at_most",
     sources_run_ahead_of_the_wallet_by_the_window_at_most},
    {"the_window_stops_growing_with_many_sources", the_window_stops_growing_with_many_sources},
    {"more_chunks_can_be_planned_on_the_way", more_chunks_can_be_planned_on_the_way},
    {"a_chunk_out_of_turn_is_not_handed_out", a_chunk_out_of_turn_is_not_handed_out},
    {"with_no_helpers_the_main_node_fetches_everything", with_no_helpers_the_main_node_fetches_everything},
  };
  for (const test &t : tests)
  {
    const int before = failures;
    const auto began = clock_type::now();
    t.run();
    const double seconds = std::chrono::duration<double>(clock_type::now() - began).count();
    std::printf("%s %s (%.2f s)\n", failures == before ? "ok    " : "FAILED", t.name, seconds);
  }
  std::printf("%d checks, %d failed\n", checks, failures);
  return failures == 0 ? 0 : 1;
}
