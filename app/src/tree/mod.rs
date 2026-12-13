pub mod art;
pub mod data;
pub mod page;
pub mod tiles;
pub mod view;

#[cfg(test)]
mod tests {
    use super::data;

    #[test]
    fn loads_latest_tree() {
        let dir = crate::engine::engine_dir();
        let version = data::latest_version(&dir).expect("version");
        let start = std::time::Instant::now();
        let tree = data::load(&dir, &version).expect("tree");
        let arcs = tree.edges.iter().filter(|e| matches!(e.shape, data::EdgeShape::Arc { .. })).count();
        println!(
            "tree {version}: {} nodes, {} edges ({arcs} arcs), bounds {:?}, classes {:?}, {:?}",
            tree.nodes.len(), tree.edges.len(), tree.bounds,
            tree.classes().iter().map(|c| c.0.as_str()).collect::<Vec<_>>(), start.elapsed()
        );
        assert!(tree.nodes.len() > 1000);
        let (sorc, start_idx) = tree.classes().into_iter().find(|c| c.0 == "Sorceress").expect("sorceress");
        let mut alloc = vec![false; tree.nodes.len()];
        alloc[start_idx] = true;
        let far = tree.nodes.iter().position(|n| n.kind == data::NodeKind::Keystone).expect("keystone");
        let path = tree.path_to(&alloc, far).expect("path");
        println!("{sorc} -> {}: {} points", tree.nodes[far].name, path.len());
        let mut near: Vec<(usize, &str)> = tree.nodes.iter().enumerate()
            .filter(|(_, n)| n.kind == data::NodeKind::Notable)
            .filter_map(|(i, n)| tree.path_to(&alloc, i).map(|p| (p.len(), n.name.as_str())))
            .collect();
        near.sort();
        println!("nearest notables: {:?}", &near[..8]);
        let missing = tree.nodes.iter().filter(|n| n.kind != data::NodeKind::ClassStart && !tree.sprites.contains_key(&n.icon)).count();
        println!("{} sprites, overlays {:?}, class art {:?}, nodes without icon sprite: {missing}",
            tree.sprites.len(), tree.overlays.keys().collect::<Vec<_>>(), tree.class_art.keys().collect::<Vec<_>>());
        assert!(tree.class_art.contains_key("Sorceress"));
        let total: usize = tree.class_art.values().map(|a| a.ascendancies.len()).sum();
        println!("ascendancies: {total}, Witch: {:?}",
            tree.class_art["Witch"].ascendancies.iter().map(|a| &a.name).collect::<Vec<_>>());
        assert!(total >= 20);
    }
}
