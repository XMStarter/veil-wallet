//! Which nodes to try, and in what order.
//!
//! The app and the command-line tool work without anything being set up:
//! where the user names no node of their own, they go to public ones that
//! are onion services. There is a list for each network a wallet can be
//! on.

use veil_wallet::Network;

use crate::OnionNode;

/// Public stagenet nodes that are onion services, from the public list at
/// monero.fail. They are here so that the command-line tool and builds of
/// the app for trying work on stagenet, whose coins are worth nothing.
/// Nobody vetted them, and three of the four appear to belong to one
/// operator.
const PUBLIC_STAGENET_NODES: &[&str] = &[
    "plowsof3t5hogddwabaeiyrno25efmzfxyro2vligremt7sxpsclfaid.onion:38089",
    "plowsofe6cleftfmk2raiw5h2x66atrik3nja4bfd3zrfa2hdlgworad.onion:38089",
    "plowsoffjexmxalw73tkjmf422gq6575fc7vicuu4javzn2ynnte6tyd.onion:38089",
    "ykqlrp7lumcik3ubzz3nfsahkbplfgqshavmgbxb4fauexqzat6idjad.onion:38089",
];

/// Public nodes of the main network that are onion services, twenty, by
/// the owner's choice of 2 December 2026 from `../check.sh nodes`
/// (`tests/node-candidates.txt`, monero.fail's list): the twenty fastest
/// in that one measurement of those that took a connection, agreed on
/// where the chain ends and served the newest hundred blocks, one of each
/// group of names that plainly belong to one operator (of a host on
/// several ports, the port of the main network's own). HashVault was on
/// the list before; plowsof is here under another of its names. Who runs
/// the others is not known: a name that is no word tells nothing, and one
/// operator may have several. A wallet asks a few of them at a time
/// whether they are there ([`crate::ASK_AT_ONCE`]), in an order new each
/// session, synchronises with one and hands its transactions to another.
///
/// What a node can and cannot do is in `docs/concept.md`: it cannot take
/// funds, it can hold back a transaction, give a wallet a wrong picture
/// of the chain, and learn when a wallet behind Tor is in use. Nobody of
/// this project has looked at how these are run. `../check.sh tor` asks
/// every one of them whether it is there. A user's own node replaces them
/// all.
const PUBLIC_MAINNET_NODES: &[&str] = &[
    "hashvaultsvg2rinvxz7kos77hdfm6zrd5yco3tx2yh2linsmusfwyad.onion:18081",
    "plowsofe6cleftfmk2raiw5h2x66atrik3nja4bfd3zrfa2hdlgworad.onion:18089",
    "thxbqz675dwyjmmb6avq4xczzp43iuo6quisg5jxhzopleq6llgblpyd.onion:18089",
    "hrgzz4caeru4ylcxvfci6pcpbkdzpyowygutuwftjdm52pty2zn3isid.onion:18089",
    "da3tvtujqb4bvhel52fy7tbyyr7zas2ahnifsfm4jziuzm3uakjzhsid.onion:18089",
    "ydljxqi53xmnhrnwltqyakundfy6bhegut6m275zevaqqpvjvmq7h7yd.onion:18089",
    "2ba4qlki7hfjieg67yhsqqhjillyqz3e67ue7ajm46xir5rqbceqayad.onion:18081",
    "udvq7fj3geowm3xdajlliyi3aohkg3wf2wndjppuyv2sxsjbm4lkwpad.onion:18089",
    "woknahuhkdag5yotwkw4shz2wrqwdwukvgpqxmsaixmc6fg3yssotjqd.onion:18089",
    "yzsivjqx4kue6znxmmgunwkdty3kslwn5texj626n3gxuq7nrcpbirid.onion:18089",
    "kukfanqnxdq2aopgvpdf73t37a2ehxevkgtjnixjbco6z4olbeewy3qd.onion:18089",
    "6ojekl3uqinseoiigf3zgfj7hvxvjld76fguygpn7u74cxbkvegtidid.onion:18089",
    "r6zthpkidwohm5bjzes4bya5vq4uogisjtvzp5dggpfidsgvyamu5zid.onion:18089",
    "ymghg4dnbpxmws7kxk5y6mxpibbarrlxhd2yupleylzcujho2crzneid.onion:18089",
    "xmrmu54zu4iyumqzlc5lrgfoej6krvrek577c5x2w7clvdobdam6hwyd.onion:18081",
    "2cnrtuprdw5ylmnusssmob5ia2tydg6bdtzjce7iyrtl3x4zgi52lrid.onion:18089",
    "waovyhgbeorma64p6cbomev4zfydua4s35gd3xdc5igtjqetzvwbtkyd.onion:18089",
    "t2ylv6zgm6xauxz2sgazvpkazxgx4mdryrvuhxjcbgrhl2u4dy4hwlad.onion:18089",
    "monerof5eqykw3hfrjmb66v7r4ft4hlilfzjw5q4huwolttutjuc5dyd.onion:18089",
    "doggettmvrazr2i5yrkcszhkdrjyooi6efuaf37zcmg7uqqprrg7ymqd.onion:18089",
];

/// The public nodes of a network, as they are written here, or none: the
/// third network Monero has, testnet, is one Veil has no use for.
pub fn public_nodes(network: Network) -> Vec<OnionNode> {
    let list: &[&str] = match network {
        Network::Mainnet => PUBLIC_MAINNET_NODES,
        Network::Stagenet => PUBLIC_STAGENET_NODES,
        Network::Testnet => &[],
    };
    list.iter()
        .map(|text| text.parse().expect("the built-in node list is valid"))
        .collect()
}

/// The nodes to try on `network`, in the order to try them: the ones the
/// user named, as named, or else the public ones in an order nobody can
/// predict.
pub fn candidates(network: Network, named: Vec<OnionNode>) -> Vec<OnionNode> {
    if !named.is_empty() {
        return named;
    }
    let mut nodes = public_nodes(network);
    shuffle(&mut nodes);
    nodes
}

/// [`candidates`] on stagenet, for the command-line tool, which knows no
/// other network.
pub fn stagenet_candidates(named: Vec<OnionNode>) -> Vec<OnionNode> {
    candidates(Network::Stagenet, named)
}

/// Fisher-Yates with the operating system's randomness. If that fails, the
/// order stays as it is, which only costs unpredictability.
fn shuffle<T>(items: &mut [T]) {
    for last in (1..items.len()).rev() {
        let mut bytes = [0u8; 8];
        if getrandom::fill(&mut bytes).is_err() {
            return;
        }
        let pick = (u64::from_le_bytes(bytes) % (last as u64 + 1)) as usize;
        items.swap(last, pick);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn named_nodes_are_used_as_given() {
        let named: Vec<OnionNode> = vec![
            PUBLIC_STAGENET_NODES[3].parse().unwrap(),
            PUBLIC_STAGENET_NODES[0].parse().unwrap(),
        ];
        assert_eq!(stagenet_candidates(named.clone()), named);
    }

    #[test]
    fn the_public_list_is_complete_whatever_the_order() {
        let mut got: Vec<String> = stagenet_candidates(Vec::new())
            .iter()
            .map(|node| node.to_string())
            .collect();
        got.sort();
        let mut expected: Vec<String> = PUBLIC_STAGENET_NODES
            .iter()
            .map(|s| s.to_string())
            .collect();
        expected.sort();
        assert_eq!(got, expected);
    }

    #[test]
    fn each_network_has_nodes_of_its_own_and_asks_them_all() {
        for (network, list) in [
            (Network::Mainnet, PUBLIC_MAINNET_NODES),
            (Network::Stagenet, PUBLIC_STAGENET_NODES),
        ] {
            let mut got: Vec<String> = candidates(network, Vec::new())
                .iter()
                .map(|node| node.to_string())
                .collect();
            got.sort();
            let mut expected: Vec<String> = list.iter().map(|s| s.to_string()).collect();
            expected.sort();
            assert_eq!(got, expected);
            // Enough of them that a transaction can go to another node
            // than the one synchronised with.
            assert!(got.len() >= 2);
            got.dedup();
            assert_eq!(got.len(), list.len(), "a node is listed twice");
        }
        // The main network's list is twenty services, each on a host of
        // its own: a group of names of one operator gave one of them.
        let mainnet = public_nodes(Network::Mainnet);
        assert_eq!(mainnet.len(), 20);
        let mut hosts: Vec<&str> = mainnet.iter().map(OnionNode::host).collect();
        hosts.sort_unstable();
        hosts.dedup();
        assert_eq!(hosts.len(), mainnet.len(), "two nodes on one host");
        // A node named by the user is used on any network, and alone.
        let named: Vec<OnionNode> = vec![PUBLIC_STAGENET_NODES[0].parse().unwrap()];
        assert_eq!(candidates(Network::Mainnet, named.clone()), named);
        assert!(candidates(Network::Testnet, Vec::new()).is_empty());
    }

    /// A node of one network answers a wallet of the other with a refusal
    /// at best. The two lists share no address, and each is on the ports
    /// its network's nodes listen on, which is how a line that was pasted
    /// into the wrong list would show.
    #[test]
    fn no_node_is_on_both_networks() {
        for node in PUBLIC_MAINNET_NODES {
            assert!(!PUBLIC_STAGENET_NODES.contains(node));
            assert!(
                node.ends_with(":18081") || node.ends_with(":18089"),
                "{node} is not on a port of the main network"
            );
        }
        for node in PUBLIC_STAGENET_NODES {
            assert!(
                node.ends_with(":38081") || node.ends_with(":38089"),
                "{node} is not on a port of stagenet"
            );
        }
    }

    #[test]
    fn shuffling_keeps_every_item() {
        let mut items: Vec<u32> = (0..50).collect();
        shuffle(&mut items);
        let mut sorted = items.clone();
        sorted.sort_unstable();
        assert_eq!(sorted, (0..50).collect::<Vec<u32>>());
        // Fifty items staying in place by chance is not going to happen.
        assert_ne!(items, sorted);
    }
}
