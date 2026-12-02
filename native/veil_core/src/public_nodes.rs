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

/// Public nodes of the main network that are onion services, sixty-one,
/// by the owner's choice of 2 December 2026 from `../check.sh nodes`
/// (`tests/node-candidates.txt`, monero.fail's list, run on commit
/// `707ad1a`). The first fifty-two are the fastest in that one
/// measurement of those that took a connection, agreed on where the chain
/// ends and served the newest blocks to the end of their minute, one of
/// each group of names that plainly belong to one operator (plowsof,
/// doggett, ravfxmr; of a host on several ports, its fastest port),
/// fastest first: the fifty chosen first, and two only on port 80, which
/// the owner let in afterwards, in their places. A port of an onion
/// service is whatever its operator chose and says nothing of the node.
/// Every name beginning `xmrnode` is left out, by the owner's word of
/// 1 December. The last nine
/// are the nodes of the list of twenty that that rule left out: HashVault,
/// which took a connection and served no block in that run, the node
/// beginning `monerof5`, which took none, and seven slower than the
/// fiftieth; the owner kept them. Who runs these is not known: a name
/// that is no word tells nothing, and one operator may have several. A
/// wallet asks a few of them at a time whether they are there
/// ([`crate::ASK_AT_ONCE`]), in an order new each session, synchronises
/// with one, takes blocks from others ([`crate::HELPERS_AT_ONCE`]) and
/// hands its transactions to another.
///
/// What a node can and cannot do is in `docs/concept.md`: it cannot take
/// funds, it can hold back a transaction, give a wallet a wrong picture
/// of the chain, and learn when a wallet behind Tor is in use. Nobody of
/// this project has looked at how these are run. `../check.sh tor` asks
/// every one of them whether it is there. A user's own node replaces them
/// all.
const PUBLIC_MAINNET_NODES: &[&str] = &[
    "plowsofe6cleftfmk2raiw5h2x66atrik3nja4bfd3zrfa2hdlgworad.onion:18089",
    "ravfxmrzi3eet62s4nkuu5sgpq6otgtffluk3ylb2kuvimtb34sonryd.onion:18089",
    "qepp36iiwbzfxxzwxa2mnwqqkgahonnx7ex5adqoywdbn7p6t5ycftqd.onion:18089",
    "azj7425hcyxzw6jxtvf3a4aw6t4rbdazywngq7jtrsoysk24btfycvad.onion:18089",
    "bwiygzgaphtphiee66uy7lykcrovtrk7i5apvvzcddayxke4rmwbkbad.onion:18089",
    "djhfu6qtzvx2zna53ubjvo3kpixek3h2epvgveguh4rtppbha7a3bqid.onion:18089",
    "udvq7fj3geowm3xdajlliyi3aohkg3wf2wndjppuyv2sxsjbm4lkwpad.onion:18089",
    "ydljxqi53xmnhrnwltqyakundfy6bhegut6m275zevaqqpvjvmq7h7yd.onion:18089",
    "hrgzz4caeru4ylcxvfci6pcpbkdzpyowygutuwftjdm52pty2zn3isid.onion:18089",
    "cwk2kjxpd267aqsoacjslrchp774rtzyepdkdbljpgl5ulj5dr2jmhqd.onion:18089",
    "ncbkcouzbqzcskr3dy26bvgzztpt7ywtjd2ly2bpv5c5zfxoht7gthad.onion:18081",
    "doggettmvrazr2i5yrkcszhkdrjyooi6efuaf37zcmg7uqqprrg7ymqd.onion:18089",
    "i4jsfwmw22yjzzmzkoc7aahiaqlyhnykn5wxel43u3o5ibz2k4275jqd.onion:18081",
    "l3pxmr2jv35mjpsatnhsyp7iv7iaz6fpzvk7pqr7h5nt2u5rxfil5lad.onion:18089",
    "4el55cipdlrofyp3d4fewcajcrpukrqkyvv6qf64jmcv44asygy3c7id.onion:80",
    "thxbqz675dwyjmmb6avq4xczzp43iuo6quisg5jxhzopleq6llgblpyd.onion:18081",
    "irsdotgovszfg73zsmi5nqguhn66sysmas7u7iwftmcuaw6so2erwdqd.onion:18089",
    "4ryb45tawbhgmwk4j3vid3igldqnbnd3gr7hj2bxcqcoptzjsmohlwqd.onion:18081",
    "hq4lqqhblwde7clrfo53oo3fersp52ncwhpoh65tu2ylcwi7aqb7fmqd.onion:18089",
    "da3tvtujqb4bvhel52fy7tbyyr7zas2ahnifsfm4jziuzm3uakjzhsid.onion:18089",
    "satoshiscgrhxc6pcgogfadkwn5z5mw2oftv7s2vnlj5dypkmqafrpid.onion:18089",
    "isxu7qp3s5qcn2mdzt4t7kopifxe7tsnne4j5vytdphnpqytti5dn5id.onion:18081",
    "mexymskdcpunttj3kozziuw62aryumjggulew2kafk7rmvkmegrrgfyd.onion:18081",
    "24kkg3rbkowv3olnossmkln74fyzrkatiu624uzm2pqd7uirqiyztvqd.onion:18081",
    "loveanvthlsepingenr7opdqy6nlhn5jidwvzzxfmwsw2rry5mn2gfqd.onion:18089",
    "waovyhgbeorma64p6cbomev4zfydua4s35gd3xdc5igtjqetzvwbtkyd.onion:18089",
    "un4yrhwq4d53caoiaadeiur5e5wgkgp74zw3p3twqh3nxh6ztz347dad.onion:18081",
    "qyxstmqgrnoafubbluenzx57vbfwfk3mbxta7ssbsrwgdzngga4ahbad.onion:18089",
    "kret5kqvfpqwk5gumt5xaiailf4avf32pbdol2inzktlpwtsddfzyvad.onion:18089",
    "3azuj5bhb2wfmowwhe5mq7b4bmspabkpfyhls43a7fmgvi6ygvonipqd.onion:18089",
    "2ba4qlki7hfjieg67yhsqqhjillyqz3e67ue7ajm46xir5rqbceqayad.onion:18081",
    "7y4dm62vqxnpzxznj4py35ezdj5fiohlj3voylzo7dz7wzmlzqgknnid.onion:18089",
    "txyetf6ldacuwjoulexcowi2dmk3aicgyvnxdw66bzuwa6jzb2q2blyd.onion:18089",
    "2chk3x3x2iyreog6y2vhljpraqmwiqdmmafhiiab443t7xyfeadqfuad.onion:18089",
    "324lxefbbfpe274fatg5lfhai5vadvjjddrrv6fuapipvutmipgn7oad.onion:18081",
    "lxmrnl2xmm2fbkiuxacup7jcvo7nfhps7q7dswwdmxcil6qfsnpxs3id.onion:18089",
    "t2ylv6zgm6xauxz2sgazvpkazxgx4mdryrvuhxjcbgrhl2u4dy4hwlad.onion:18089",
    "nij52urio7xdxnqnmtg3656t25moywoj2y6knj4iume5a3lusrxjbmyd.onion:18089",
    "ngh3rm7ud3v5k6ljgbr5mqpvgjs4ixhiavj64s5x4kleg2wpjoyyirqd.onion:18089",
    "lsqgmsivb7inlybhrlix5lq3qkeklittvjeoqycyhd5bqd4fkqsadoid.onion:18089",
    "fnbvtgj2bwn7qmjq2d64ywogjdpaeibtvmd5fg27cwrjm45sbqxl2lyd.onion:18089",
    "7svjt4tvl5jj327krgtbhkapecla2vraeo7rvgb5gka77k2izn4korad.onion:18089",
    "fz2lbxvjob6ifeonngaep2xvf2ypxjjn23i3ncblcxjreovev56ubyyd.onion:18089",
    "5t4hp2ea6yi7v4yoexkansebpqvz2nwxw25rcsy6rlsr5rckn43h2aqd.onion:18081",
    "twiy7ceov5gskxlsqfsmlubbivse5duo3ro7xmrimrgfp3whwfmzi4id.onion:18081",
    "dtrnd4in2igrtfx2c45ghf2drns3doddmcsfy6b5gjw5iinukd33slqd.onion:18089",
    "gigachadtqj4abhtjyuwhmduwfavnsgduyoepin7yslefpc2k465zaad.onion:80",
    "ulmlrardljg3r6urejlm6c2tikp3krvkupmdnueahmj33vl5ztez7jqd.onion:18081",
    "najws5d7tpmggnlnk5ixdpp2fxf6ihajvza7fvnapr7cxor4ryd5clad.onion:18089",
    "lalo2dsxidosy3qrgnph2il5lvxdeyuyva4zn5rejajwxhjzo2lz6kqd.onion:18081",
    "muuy3c4gpsspzv7h6rfrm26e2cowdvyieqsz3juucjd3fxhs7hddamad.onion:18089",
    "woknahuhkdag5yotwkw4shz2wrqwdwukvgpqxmsaixmc6fg3yssotjqd.onion:18089",
    // The nine of the twenty that the rule left out, kept by the owner's
    // word.
    "hashvaultsvg2rinvxz7kos77hdfm6zrd5yco3tx2yh2linsmusfwyad.onion:18081",
    "6ojekl3uqinseoiigf3zgfj7hvxvjld76fguygpn7u74cxbkvegtidid.onion:18089",
    "kukfanqnxdq2aopgvpdf73t37a2ehxevkgtjnixjbco6z4olbeewy3qd.onion:18089",
    "ymghg4dnbpxmws7kxk5y6mxpibbarrlxhd2yupleylzcujho2crzneid.onion:18089",
    "r6zthpkidwohm5bjzes4bya5vq4uogisjtvzp5dggpfidsgvyamu5zid.onion:18089",
    "xmrmu54zu4iyumqzlc5lrgfoej6krvrek577c5x2w7clvdobdam6hwyd.onion:18081",
    "yzsivjqx4kue6znxmmgunwkdty3kslwn5texj626n3gxuq7nrcpbirid.onion:18089",
    "2cnrtuprdw5ylmnusssmob5ia2tydg6bdtzjce7iyrtl3x4zgi52lrid.onion:18089",
    "monerof5eqykw3hfrjmb66v7r4ft4hlilfzjw5q4huwolttutjuc5dyd.onion:18089",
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
        // The main network's list is sixty-one services, each on a host
        // of its own: a group of names of one operator gave one of them.
        let mainnet = public_nodes(Network::Mainnet);
        assert_eq!(mainnet.len(), 61);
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
    /// into the wrong list would show. A node of the main network may
    /// also be on port 80, which onion services often use: the port of an
    /// onion service is whatever its operator chose.
    #[test]
    fn no_node_is_on_both_networks() {
        for node in PUBLIC_MAINNET_NODES {
            assert!(!PUBLIC_STAGENET_NODES.contains(node));
            assert!(
                node.ends_with(":18081") || node.ends_with(":18089") || node.ends_with(":80"),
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
