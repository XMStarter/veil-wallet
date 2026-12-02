// Copyright (c) 2026 the Veil authors. MIT licence; see LICENSE at the top of
// Veil's repository. Part of Veil's changes to the Monero wallet library: it
// is copied into src/wallet of the library's source tree by
// native/wallet_lib/build.sh, next to the patches that use it.
//
// Blocks fetched from several nodes at once, in pieces ("chunks") of a
// fixed number of blocks, and handed to the wallet in order.
//
// This file knows nothing of Monero. It decides which source fetches which
// chunk and when, keeps what has come until the wallet takes it, and
// drops sources that are slow, silent or wrong. What a chunk is, how it is
// fetched and how it is checked is the caller's: a `source` fetches one
// chunk by its number and says whether it is good, and `link` says whether
// a chunk follows on from the ones handed out before it. That way all of
// the deciding can be tested on its own (native/wallet_lib/tests).
//
// Source 0 is the main node, the one the wallet synchronises with and
// whose list of block hashes every chunk is held against. It is trusted as
// the wallet trusts its node without this file; it is never left for being
// slow, and if it fails, the whole fetch gives way to the wallet's own way
// of asking that node (`taken::fallback`). Sources 1 to `helpers` are
// other nodes, in the order they may be used: `at_once` of them work at a
// time, and each one left is replaced by the next one not yet used.
//
// Helpers that find another chain than the main node's: one such is wrong
// and is left. Two, at whatever heights, make the main node the one that is
// wrong (`taken::main_suspect`), and neither of them is counted as wrong.
// Until a helper has found the main node's chain to be its own, the main
// node's chunks are held back from the wallet (for `hold_at_most`, while
// any helper is at work), so that a main node on another chain is found
// out before the wallet has taken more than its first answer from it: the
// wallet library undoes no more than a hundred blocks that turn out to be
// of another chain.
//
// How the work is shared so that no source stands idle while another
// works: each source has a thread of its own, takes the lowest chunk that
// nobody is fetching, and takes the next as soon as it is done. Fast
// sources therefore fetch more. The chunks handed to the wallet are
// strictly in order, so a source may run ahead of the wallet, by at most
// `chunks_per_source` chunks for each working source and `window_at_most`
// in all, though never fewer than one for each (the window). When
// the chunk the wallet waits for is still on its way after
// `hedge_factor` times the usual time for a chunk, a source that has
// nothing else to do fetches it as well, and the first good copy counts.
//
// Threads: the workers are detached. Everything they touch is in the
// shared state and their own source; when the fetch is destroyed they
// finish what they are fetching, throw it away and end. So a caller is
// never held up by a source that is in the middle of a long answer.

#pragma once

#include <algorithm>
#include <chrono>
#include <condition_variable>
#include <cstddef>
#include <cstdint>
#include <functional>
#include <map>
#include <memory>
#include <mutex>
#include <set>
#include <thread>
#include <utility>
#include <vector>

namespace veil
{

// What became of one attempt to fetch a chunk.
enum class fetch_verdict
{
  // The chunk is what the main node's list says it is.
  good,
  // No chunk: the source did not answer, answered with an error, or
  // answered with fewer blocks than were asked for. Nothing it said is
  // held against it beyond this fetch.
  failed,
  // The source sent something that is not the chunk asked for: blocks that
  // are not those of the main node's list, or data that does not hold
  // together. It is not asked anything again.
  wrong,
  // The chunk is as listed, but parts of it cannot be checked (see
  // `link`). From the main node it counts as good; from any other node it
  // is fetched again from the main node.
  uncheckable,
};

template <class Chunk>
struct fetch_result
{
  fetch_verdict verdict = fetch_verdict::failed;
  // For `good` and `uncheckable`.
  std::shared_ptr<Chunk> chunk;
  // How much was received, for telling how fast the source is.
  uint64_t bytes = 0;
  // For `wrong`: the source's blocks are those of another chain than the
  // main node's. Left unset for any other kind of wrong.
  bool differs = false;
};

// Whether a chunk that is good by itself follows on from those handed out
// before it.
enum class link_verdict
{
  linked,
  // It does not: the source is treated as having sent something wrong.
  wrong,
  // Whether it does cannot be told; it is fetched again from the main node.
  unlinkable,
};

struct fetch_settings
{
  // Helpers working at a time, besides the main node.
  std::size_t at_once = 3;
  // How far the sources may run ahead of the wallet, in chunks for each
  // working source...
  std::size_t chunks_per_source = 2;
  // ...and in all, so that more helpers do not mean more blocks held that
  // the wallet has not scanned: with chunks of a hundred blocks on the
  // main network, some eighty megabytes. Never fewer than one chunk for
  // each working source, or a source would stand idle.
  std::size_t window_at_most = 16;
  // A helper is left when it fetches at less than this part of the median
  // speed of the other sources...
  double slow_part = 1.0 / 3.0;
  // ...once it has fetched this many chunks.
  std::size_t judged_after = 2;
  // The chunk the wallet waits for is fetched a second time once it has
  // been on its way this many times the median time for a chunk...
  double hedge_factor = 2.0;
  // ...and never sooner than this, and only once that median rests on
  // this many chunks.
  std::chrono::milliseconds hedge_at_least{5000};
  std::size_t hedge_after_samples = 3;
  // How many helpers have to find another chain than the main node's
  // before the main node is the one held to be wrong.
  std::size_t disagreeing = 2;
  // How long the main node's chunks may be held back for want of a helper
  // that has found its chain to be their own, from the start.
  std::chrono::milliseconds hold_at_most{60000};
  // How often a waiting thread looks again without being woken.
  std::chrono::milliseconds look_every{100};
};

template <class Chunk>
class parallel_fetch
{
public:
  // One node. Each source is used by one thread only, the one it was
  // opened on.
  class source
  {
  public:
    virtual ~source() = default;
    virtual fetch_result<Chunk> fetch(uint64_t chunk) = 0;
  };

  // Opens source `which`: 0 is the main node, 1 and on are the helpers. It
  // runs on that source's thread and may block; it must not touch
  // anything that may be gone by then. Returning nothing counts as a
  // failed fetch.
  using open_fn = std::function<std::unique_ptr<source>(std::size_t which)>;
  // Says whether `chunk`, good by itself, follows on from the chunks handed
  // out so far, and if so takes it as the last one. Called once for every
  // chunk handed out, in order, never two at a time. `from_main` says that
  // the main node sent it.
  using link_fn = std::function<link_verdict(const Chunk &chunk, bool from_main)>;

  enum class taken_kind
  {
    // `chunk` is the next one.
    chunk,
    // `stop` said to stop.
    stopped,
    // The main node failed, or a chunk to be taken is not planned: the
    // caller goes on without this.
    fallback,
    // Helpers that agree with each other found another chain than the
    // main node's: the main node is the one to leave.
    main_suspect,
  };

  struct taken
  {
    taken_kind kind = taken_kind::fallback;
    std::shared_ptr<Chunk> chunk;
  };

  // `chunks` chunks are planned, numbered from 0; `extend` plans more.
  parallel_fetch(std::size_t helpers, uint64_t chunks, open_fn open, link_fn link,
                 fetch_settings settings = fetch_settings())
    : m_state(std::make_shared<state>())
  {
    m_state->helpers = helpers;
    m_state->planned = chunks;
    m_state->open = std::move(open);
    m_state->link = std::move(link);
    m_state->settings = settings;
    m_state->sources.resize(helpers + 1);
    m_state->began = std::chrono::steady_clock::now();
    std::lock_guard<std::mutex> lock(m_state->mutex);
    start(m_state, 0);
    for (std::size_t i = 0; i < settings.at_once; ++i)
      start_next_helper(m_state);
  }

  parallel_fetch(const parallel_fetch &) = delete;
  parallel_fetch &operator=(const parallel_fetch &) = delete;

  ~parallel_fetch()
  {
    std::lock_guard<std::mutex> lock(m_state->mutex);
    m_state->stopping = true;
    m_state->woken.notify_all();
  }

  // Waits for chunk `number`, which has to be the next one, and hands it
  // over. Asks `stop` about every `look_every`.
  taken take(uint64_t number, const std::function<bool()> &stop)
  {
    std::unique_lock<std::mutex> lock(m_state->mutex);
    state &s = *m_state;
    for (;;)
    {
      if (s.outcome != taken_kind::chunk)
        return taken{s.outcome, nullptr};
      if (number != s.next || number >= s.planned)
        return taken{taken_kind::fallback, nullptr};
      auto found = s.slots.find(number);
      if (found != s.slots.end() && found->second.chunk && !held_back(s, found->second))
      {
        slot &here = found->second;
        const bool from_main = here.from == 0;
        const link_verdict verdict = s.link(*here.chunk, from_main);
        if (verdict == link_verdict::linked)
        {
          taken result{taken_kind::chunk, std::move(here.chunk)};
          s.slots.erase(found);
          ++s.next;
          s.woken.notify_all();
          return result;
        }
        const std::size_t from = here.from;
        here.chunk.reset();
        if (from_main)
        {
          // The main node's own chunks do not follow on from each other.
          fail(s, taken_kind::fallback);
          continue;
        }
        if (verdict == link_verdict::unlinkable)
        {
          here.main_only = true;
        }
        else
        {
          found_wrong(s, from, false);
          leave(m_state, from);
        }
        s.woken.notify_all();
        continue;
      }
      if (stop())
        return taken{taken_kind::stopped, nullptr};
      s.woken.wait_for(lock, s.settings.look_every);
    }
  }

  // Plans chunks up to `chunks`, which only ever grows.
  void extend(uint64_t chunks)
  {
    std::lock_guard<std::mutex> lock(m_state->mutex);
    m_state->planned = std::max(m_state->planned, chunks);
    m_state->woken.notify_all();
  }

  uint64_t planned() const
  {
    std::lock_guard<std::mutex> lock(m_state->mutex);
    return m_state->planned;
  }

  // The number of the chunk `take` hands out next.
  uint64_t next() const
  {
    std::lock_guard<std::mutex> lock(m_state->mutex);
    return m_state->next;
  }

  // How many chunks may be on their way or waiting at once now.
  uint64_t window() const
  {
    std::lock_guard<std::mutex> lock(m_state->mutex);
    return window(*m_state);
  }

  // The helpers that sent something wrong, by their number. Those on
  // another chain than the main node's are among them unless they made the
  // main node suspect.
  std::vector<std::size_t> wrong_helpers() const
  {
    std::lock_guard<std::mutex> lock(m_state->mutex);
    std::set<std::size_t> wrong = m_state->wrong;
    if (m_state->outcome != taken_kind::main_suspect)
      wrong.insert(m_state->differing.begin(), m_state->differing.end());
    return std::vector<std::size_t>(wrong.begin(), wrong.end());
  }

  // The helpers that have been asked for anything, by their number.
  std::vector<std::size_t> helpers_used() const
  {
    std::lock_guard<std::mutex> lock(m_state->mutex);
    std::vector<std::size_t> used;
    for (std::size_t i = 1; i < m_state->sources.size(); ++i)
      if (m_state->sources[i].is != phase::unused)
        used.push_back(i);
    return used;
  }

private:
  enum class phase
  {
    unused,
    working,
    // Left: slow, silent, failed or wrong. Its thread ends after its fetch.
    left,
  };

  struct source_state
  {
    phase is = phase::unused;
    std::size_t chunks = 0;
    uint64_t bytes = 0;
    double seconds = 0;
  };

  struct slot
  {
    // The sources fetching it now.
    std::set<std::size_t> fetching;
    // When it was first given to a source.
    std::chrono::steady_clock::time_point since;
    // Only the main node may fetch it.
    bool main_only = false;
    // Arrived and not taken yet, from `from`.
    std::shared_ptr<Chunk> chunk;
    std::size_t from = 0;
  };

  struct state
  {
    mutable std::mutex mutex;
    std::condition_variable woken;
    bool stopping = false;
    taken_kind outcome = taken_kind::chunk;
    std::size_t helpers = 0;
    std::size_t next_helper = 1;
    uint64_t planned = 0;
    uint64_t next = 0;
    std::map<uint64_t, slot> slots;
    std::vector<source_state> sources;
    std::set<std::size_t> wrong;
    // Helpers that found another chain than the main node's.
    std::set<std::size_t> differing;
    // Chunks from helpers that were the main node's.
    std::size_t agreed = 0;
    std::chrono::steady_clock::time_point began;
    // How long good chunks took, in seconds.
    std::vector<double> durations;
    open_fn open;
    link_fn link;
    fetch_settings settings;
  };

  std::shared_ptr<state> m_state;

  static std::size_t working(const state &s)
  {
    std::size_t count = 0;
    for (const source_state &source : s.sources)
      if (source.is == phase::working)
        ++count;
    return count;
  }

  static uint64_t window(const state &s)
  {
    const uint64_t sources = working(s);
    const uint64_t wanted = std::min<uint64_t>(s.settings.chunks_per_source * sources, s.settings.window_at_most);
    return std::max<uint64_t>({2, sources, wanted});
  }

  static double median(std::vector<double> values)
  {
    if (values.empty())
      return 0;
    std::sort(values.begin(), values.end());
    const std::size_t middle = values.size() / 2;
    return values.size() % 2 ? values[middle] : (values[middle - 1] + values[middle]) / 2;
  }

  static void fail(state &s, taken_kind outcome)
  {
    if (s.outcome == taken_kind::chunk)
      s.outcome = outcome;
    s.woken.notify_all();
  }

  // Called with the lock held.
  static void start(const std::shared_ptr<state> &shared, std::size_t which)
  {
    shared->sources[which].is = phase::working;
    std::thread([shared, which]() { work(shared, which); }).detach();
  }

  // Called with the lock held.
  static void start_next_helper(const std::shared_ptr<state> &shared)
  {
    state &s = *shared;
    if (s.stopping || s.outcome != taken_kind::chunk)
      return;
    while (s.next_helper <= s.helpers)
    {
      const std::size_t which = s.next_helper++;
      if (s.sources[which].is == phase::unused)
      {
        start(shared, which);
        return;
      }
    }
  }

  // Called with the lock held. The helper's thread ends after its fetch;
  // the next helper not used yet takes its place.
  static void leave(const std::shared_ptr<state> &shared, std::size_t which)
  {
    state &s = *shared;
    if (which == 0 || s.sources[which].is != phase::working)
      return;
    s.sources[which].is = phase::left;
    start_next_helper(shared);
    s.woken.notify_all();
  }

  static void found_wrong(state &s, std::size_t which, bool differs)
  {
    if (!differs)
    {
      s.wrong.insert(which);
      return;
    }
    s.differing.insert(which);
    if (s.differing.size() >= s.settings.disagreeing)
      fail(s, taken_kind::main_suspect);
  }

  // Whether a chunk of the main node's waits: no helper has found the main
  // node's chain to be its own yet, one may still, and it has not been
  // waited for too long.
  static bool held_back(const state &s, const slot &here)
  {
    if (here.from != 0 || s.agreed > 0)
      return false;
    if (std::chrono::steady_clock::now() - s.began >= s.settings.hold_at_most)
      return false;
    for (std::size_t i = 1; i < s.sources.size(); ++i)
      if (s.sources[i].is == phase::working)
        return true;
    return false;
  }

  // Which chunk source `which` fetches next, if any. Called with the lock
  // held.
  static bool pick(state &s, std::size_t which, uint64_t &chunk)
  {
    const uint64_t end = std::min(s.planned, s.next + window(s));
    for (uint64_t number = s.next; number < end; ++number)
    {
      auto found = s.slots.find(number);
      if (found == s.slots.end())
      {
        chunk = number;
        return true;
      }
      const slot &here = found->second;
      if (here.chunk || !here.fetching.empty())
        continue;
      if (here.main_only && which != 0)
        continue;
      chunk = number;
      return true;
    }
    // Nothing free: perhaps the chunk the wallet waits for is overdue.
    if (s.next >= s.planned || s.durations.size() < s.settings.hedge_after_samples)
      return false;
    auto found = s.slots.find(s.next);
    if (found == s.slots.end())
      return false;
    const slot &here = found->second;
    if (here.chunk || here.fetching.empty() || here.fetching.count(which) || here.fetching.size() >= 2)
      return false;
    if (here.main_only && which != 0)
      return false;
    const double usual = median(s.durations);
    const auto overdue = std::max<std::chrono::steady_clock::duration>(
      s.settings.hedge_at_least,
      std::chrono::duration_cast<std::chrono::steady_clock::duration>(
        std::chrono::duration<double>(usual * s.settings.hedge_factor)));
    if (std::chrono::steady_clock::now() - here.since < overdue)
      return false;
    chunk = s.next;
    return true;
  }

  // Called with the lock held, after a good chunk from a helper.
  static void judge_speed(const std::shared_ptr<state> &shared, std::size_t which)
  {
    state &s = *shared;
    const source_state &mine = s.sources[which];
    if (which == 0 || mine.chunks < s.settings.judged_after || mine.seconds <= 0)
      return;
    std::vector<double> others;
    for (std::size_t i = 0; i < s.sources.size(); ++i)
    {
      const source_state &other = s.sources[i];
      if (i != which && other.chunks > 0 && other.seconds > 0)
        others.push_back(other.bytes / other.seconds);
    }
    if (others.size() < 2)
      return;
    if (mine.bytes / mine.seconds < median(others) * s.settings.slow_part)
      leave(shared, which);
  }

  static void work(std::shared_ptr<state> shared, std::size_t which)
  {
    state &s = *shared;
    std::unique_ptr<source> link;
    try
    {
      link = s.open(which);
    }
    catch (...)
    {
    }
    std::unique_lock<std::mutex> lock(s.mutex);
    if (!link)
    {
      if (which == 0)
        fail(s, taken_kind::fallback);
      else
        leave(shared, which);
    }
    while (link && !s.stopping && s.outcome == taken_kind::chunk && s.sources[which].is == phase::working)
    {
      uint64_t number = 0;
      if (!pick(s, which, number))
      {
        s.woken.wait_for(lock, s.settings.look_every);
        continue;
      }
      slot &mine = s.slots[number];
      if (mine.fetching.empty())
        mine.since = std::chrono::steady_clock::now();
      mine.fetching.insert(which);
      lock.unlock();

      const auto began = std::chrono::steady_clock::now();
      fetch_result<Chunk> result;
      try
      {
        result = link->fetch(number);
      }
      catch (...)
      {
        result = fetch_result<Chunk>();
      }
      const double took = std::chrono::duration<double>(std::chrono::steady_clock::now() - began).count();

      lock.lock();
      auto found = s.slots.find(number);
      if (found != s.slots.end())
        found->second.fetching.erase(which);
      if (s.stopping)
        break;
      const bool wanted = number >= s.next && found != s.slots.end() && !found->second.chunk;
      fetch_verdict verdict = result.verdict;
      if (verdict == fetch_verdict::uncheckable && which == 0)
        verdict = fetch_verdict::good;
      if (verdict == fetch_verdict::good && !result.chunk)
        verdict = fetch_verdict::failed;
      switch (verdict)
      {
      case fetch_verdict::good:
      {
        source_state &me = s.sources[which];
        ++me.chunks;
        me.bytes += result.bytes;
        me.seconds += took;
        s.durations.push_back(took);
        if (which != 0)
          ++s.agreed;
        if (wanted)
        {
          found->second.chunk = std::move(result.chunk);
          found->second.from = which;
        }
        judge_speed(shared, which);
        break;
      }
      case fetch_verdict::uncheckable:
        if (wanted)
          found->second.main_only = true;
        break;
      case fetch_verdict::failed:
        if (which == 0)
          fail(s, taken_kind::fallback);
        else
          leave(shared, which);
        break;
      case fetch_verdict::wrong:
        if (which == 0)
        {
          fail(s, taken_kind::fallback);
          break;
        }
        found_wrong(s, which, result.differs);
        leave(shared, which);
        break;
      }
      s.woken.notify_all();
    }
    // The source is closed after the lock is let go: closing a connection
    // can take a moment.
    lock.unlock();
    link.reset();
  }
};

} // namespace veil
