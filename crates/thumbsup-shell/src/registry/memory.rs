//! In-memory registry backend for deterministic tests.

use std::collections::HashMap;

use super::backend::RegistryBackend;
use super::types::{Hive, RegValue, RegistryError};

fn norm(s: &str) -> String {
    s.to_ascii_lowercase()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OpKind {
    Read,
    Write,
    EnsureKey,
    DeleteValue,
    DeleteKey,
    KeyIsEmpty,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InjectStage {
    /// Fail without applying the mutation.
    Before,
    /// Apply mutation, then return the error (interrupt after success).
    After,
}

#[derive(Debug, Clone)]
pub struct Injection {
    pub op: OpKind,
    /// Substring match on path (case-insensitive). Empty = any.
    pub path_contains: String,
    /// Exact value name match (case-insensitive). None = any.
    pub name: Option<String>,
    pub stage: InjectStage,
    pub error: RegistryError,
    pub remaining: u32,
}

#[derive(Default)]
struct KeyNode {
    /// Normalized name → (display name, value)
    values: HashMap<String, (String, RegValue)>,
    /// Normalized segment → child
    children: HashMap<String, KeyNode>,
}

pub struct MemoryBackend {
    hives: HashMap<Hive, KeyNode>,
    injections: Vec<Injection>,
}

impl MemoryBackend {
    pub fn new() -> Self {
        Self {
            hives: HashMap::new(),
            injections: Vec::new(),
        }
    }

    pub fn inject(&mut self, inj: Injection) {
        self.injections.push(inj);
    }

    pub fn clear_injections(&mut self) {
        self.injections.clear();
    }

    fn take_injection(
        &mut self,
        op: OpKind,
        path: &str,
        name: Option<&str>,
    ) -> Option<(InjectStage, RegistryError)> {
        let path_n = norm(path);
        let name_n = name.map(norm);
        let pos = self.injections.iter().position(|inj| {
            if inj.remaining == 0 || inj.op != op {
                return false;
            }
            if !inj.path_contains.is_empty() && !path_n.contains(&norm(&inj.path_contains)) {
                return false;
            }
            if let Some(ref want) = inj.name {
                match &name_n {
                    Some(n) if *n == norm(want) => {}
                    _ => return false,
                }
            }
            true
        })?;
        let inj = &mut self.injections[pos];
        inj.remaining = inj.remaining.saturating_sub(1);
        Some((inj.stage, inj.error.clone()))
    }

    fn root_mut(&mut self, hive: Hive) -> &mut KeyNode {
        self.hives.entry(hive).or_default()
    }

    fn root(&self, hive: Hive) -> Option<&KeyNode> {
        self.hives.get(&hive)
    }

    fn walk<'a>(node: &'a KeyNode, path: &str) -> Option<&'a KeyNode> {
        let mut cur = node;
        for seg in path.split('\\').filter(|s| !s.is_empty()) {
            cur = cur.children.get(&norm(seg))?;
        }
        Some(cur)
    }

    fn walk_mut<'a>(node: &'a mut KeyNode, path: &str) -> Option<&'a mut KeyNode> {
        let mut cur = node;
        for seg in path.split('\\').filter(|s| !s.is_empty()) {
            cur = cur.children.get_mut(&norm(seg))?;
        }
        Some(cur)
    }

    fn ensure_walk(node: &mut KeyNode, path: &str) -> bool {
        let mut cur = node;
        let mut created_leaf = false;
        let segments: Vec<&str> = path.split('\\').filter(|s| !s.is_empty()).collect();
        if segments.is_empty() {
            return false;
        }
        for (i, seg) in segments.iter().enumerate() {
            let key = norm(seg);
            let is_last = i + 1 == segments.len();
            if !cur.children.contains_key(&key) {
                cur.children.insert(key.clone(), KeyNode::default());
                if is_last {
                    created_leaf = true;
                }
            }
            cur = cur.children.get_mut(&key).unwrap();
        }
        created_leaf
    }
}

impl Default for MemoryBackend {
    fn default() -> Self {
        Self::new()
    }
}

impl RegistryBackend for MemoryBackend {
    fn read_value(
        &self,
        root: Hive,
        path: &str,
        name: &str,
    ) -> Result<Option<RegValue>, RegistryError> {
        // Injection for reads is handled by MemoryBackendCell (interior mutability).
        let Some(hive) = self.root(root) else {
            return Ok(None);
        };
        let Some(node) = Self::walk(hive, path) else {
            return Ok(None);
        };
        Ok(node.values.get(&norm(name)).map(|(_, v)| v.clone()))
    }

    fn write_value(
        &mut self,
        root: Hive,
        path: &str,
        name: &str,
        value: &RegValue,
    ) -> Result<(), RegistryError> {
        if let Some((stage, err)) = self.take_injection(OpKind::Write, path, Some(name)) {
            if stage == InjectStage::Before {
                return Err(err);
            }
            self.write_value_inner(root, path, name, value)?;
            return Err(err);
        }
        self.write_value_inner(root, path, name, value)
    }

    fn ensure_key(&mut self, root: Hive, path: &str) -> Result<bool, RegistryError> {
        if let Some((stage, err)) = self.take_injection(OpKind::EnsureKey, path, None) {
            if stage == InjectStage::Before {
                return Err(err);
            }
            let _created = self.ensure_key_inner(root, path)?;
            return Err(err);
        }
        self.ensure_key_inner(root, path)
    }

    fn delete_value(&mut self, root: Hive, path: &str, name: &str) -> Result<(), RegistryError> {
        if let Some((stage, err)) = self.take_injection(OpKind::DeleteValue, path, Some(name)) {
            if stage == InjectStage::Before {
                return Err(err);
            }
            self.delete_value_inner(root, path, name)?;
            return Err(err);
        }
        self.delete_value_inner(root, path, name)
    }

    fn delete_key(&mut self, root: Hive, path: &str) -> Result<(), RegistryError> {
        if let Some((stage, err)) = self.take_injection(OpKind::DeleteKey, path, None) {
            if stage == InjectStage::Before {
                return Err(err);
            }
            self.delete_key_inner(root, path)?;
            return Err(err);
        }
        self.delete_key_inner(root, path)
    }

    fn key_is_empty(&self, root: Hive, path: &str) -> Result<bool, RegistryError> {
        let Some(hive) = self.root(root) else {
            return Ok(true);
        };
        let Some(node) = Self::walk(hive, path) else {
            return Ok(true);
        };
        Ok(node.values.is_empty() && node.children.is_empty())
    }
}

impl MemoryBackend {
    fn write_value_inner(
        &mut self,
        root: Hive,
        path: &str,
        name: &str,
        value: &RegValue,
    ) -> Result<(), RegistryError> {
        Self::ensure_walk(self.root_mut(root), path);
        let node = Self::walk_mut(self.root_mut(root), path).expect("just ensured");
        node.values
            .insert(norm(name), (name.to_string(), value.clone()));
        Ok(())
    }

    fn ensure_key_inner(&mut self, root: Hive, path: &str) -> Result<bool, RegistryError> {
        Ok(Self::ensure_walk(self.root_mut(root), path))
    }

    fn delete_value_inner(
        &mut self,
        root: Hive,
        path: &str,
        name: &str,
    ) -> Result<(), RegistryError> {
        if let Some(hive) = self.hives.get_mut(&root) {
            if let Some(node) = Self::walk_mut(hive, path) {
                node.values.remove(&norm(name));
            }
        }
        Ok(())
    }

    fn delete_key_inner(&mut self, root: Hive, path: &str) -> Result<(), RegistryError> {
        let segments: Vec<&str> = path.split('\\').filter(|s| !s.is_empty()).collect();
        if segments.is_empty() {
            return Ok(());
        }
        let Some(hive) = self.hives.get_mut(&root) else {
            return Ok(());
        };
        if segments.len() == 1 {
            hive.children.remove(&norm(segments[0]));
            return Ok(());
        }
        let parent_path = segments[..segments.len() - 1].join("\\");
        let leaf = segments[segments.len() - 1];
        if let Some(parent) = Self::walk_mut(hive, &parent_path) {
            parent.children.remove(&norm(leaf));
        }
        Ok(())
    }

    /// Read with injection support (mutable).
    pub fn read_value_mut(
        &mut self,
        root: Hive,
        path: &str,
        name: &str,
    ) -> Result<Option<RegValue>, RegistryError> {
        if let Some((stage, err)) = self.take_injection(OpKind::Read, path, Some(name)) {
            let _ = stage; // reads only Before
            return Err(err);
        }
        let Some(hive) = self.root(root) else {
            return Ok(None);
        };
        let Some(node) = Self::walk(hive, path) else {
            return Ok(None);
        };
        Ok(node.values.get(&norm(name)).map(|(_, v)| v.clone()))
    }
}

/// Wrapper so `RegistryBackend::read_value` works with injection via RefCell.
pub struct MemoryBackendCell {
    inner: std::cell::RefCell<MemoryBackend>,
}

impl MemoryBackendCell {
    pub fn new() -> Self {
        Self {
            inner: std::cell::RefCell::new(MemoryBackend::new()),
        }
    }

    pub fn with(backend: MemoryBackend) -> Self {
        Self {
            inner: std::cell::RefCell::new(backend),
        }
    }

    pub fn borrow_mut(&self) -> std::cell::RefMut<'_, MemoryBackend> {
        self.inner.borrow_mut()
    }

    pub fn inject(&self, inj: Injection) {
        self.inner.borrow_mut().inject(inj);
    }

    pub fn clear_injections(&self) {
        self.inner.borrow_mut().clear_injections();
    }
}

impl Default for MemoryBackendCell {
    fn default() -> Self {
        Self::new()
    }
}

impl RegistryBackend for MemoryBackendCell {
    fn read_value(
        &self,
        root: Hive,
        path: &str,
        name: &str,
    ) -> Result<Option<RegValue>, RegistryError> {
        self.inner.borrow_mut().read_value_mut(root, path, name)
    }

    fn write_value(
        &mut self,
        root: Hive,
        path: &str,
        name: &str,
        value: &RegValue,
    ) -> Result<(), RegistryError> {
        self.inner.borrow_mut().write_value(root, path, name, value)
    }

    fn ensure_key(&mut self, root: Hive, path: &str) -> Result<bool, RegistryError> {
        self.inner.borrow_mut().ensure_key(root, path)
    }

    fn delete_value(&mut self, root: Hive, path: &str, name: &str) -> Result<(), RegistryError> {
        self.inner.borrow_mut().delete_value(root, path, name)
    }

    fn delete_key(&mut self, root: Hive, path: &str) -> Result<(), RegistryError> {
        self.inner.borrow_mut().delete_key(root, path)
    }

    fn key_is_empty(&self, root: Hive, path: &str) -> Result<bool, RegistryError> {
        self.inner.borrow().key_is_empty(root, path)
    }
}
