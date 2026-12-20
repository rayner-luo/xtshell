<script setup lang="ts">
import { computed, onMounted } from "vue";
import { useSessionStore } from "../stores/session";
import { useProfilesStore } from "../stores/profiles";
import { useSftpStore } from "../stores/sftp";
import { openCtxMenu } from "../composables/contextMenu";
import SidebarTreeNode from "./SidebarTreeNode.vue";
import SftpPanel from "./SftpPanel.vue";
import { SessionIcon, SftpIcon } from "./icons";

const sessionStore = useSessionStore();
const profilesStore = useProfilesStore();
const sftpStore = useSftpStore();

const collapsed = computed(() => sessionStore.sidebarCollapsed);
// 仅 SSH 会话可启用 SFTP 页签
const sftpEnabled = computed(
  () => sessionStore.activeSession?.protocol === "ssh",
);

// 面板状态放 session store（工具栏 SFTP 按钮可远程切换）
const activePanel = computed<"sessions" | "sftp">(() =>
  sessionStore.sftpPanelActive ? "sftp" : "sessions",
);

function openPanel(id: "sessions" | "sftp") {
  if (id === "sftp" && !sftpEnabled.value) return;
  sessionStore.sftpPanelActive = id === "sftp";
  sessionStore.sidebarCollapsed = false;
  if (id === "sftp" && sessionStore.activeId) {
    void sftpStore.openPanelAndConnect(sessionStore.activeId);
  }
}

const rootFolders = computed(() => profilesStore.childrenOf(null));
const rootSessions = computed(() => profilesStore.sessionsIn(null));

onMounted(async () => {
  await profilesStore.refresh();
});

function sidebarMenu(e: MouseEvent) {
  openCtxMenu(e, [
    { label: "新建连接", action: () => profilesStore.openNew(null) },
    {
      label: "新建目录",
      action: () => profilesStore.newFolder("新建目录", null),
    },
    { label: "刷新", action: () => profilesStore.refresh() },
  ]);
}

async function onRootDrop(e: DragEvent) {
  e.preventDefault();
  const folderId = e.dataTransfer!.getData("xtshell/folder");
  if (folderId) {
    await profilesStore.dropFolder(folderId, null);
    return;
  }
  const profileId = e.dataTransfer!.getData("xtshell/profile");
  if (profileId) await profilesStore.dropProfile(profileId, null);
}
</script>

<template>
  <div class="sidebar" :class="{ collapsed }">
    <div class="sidebar-rail">
      <button
        class="collapse-btn"
        :title="collapsed ? '展开侧栏' : '收起侧栏'"
        @click="sessionStore.toggleSidebar()"
      >
        {{ collapsed ? "»" : "«" }}
      </button>
      <button
        class="rail-tab"
        :class="{ active: activePanel === 'sessions' }"
        title="会话"
        @click="openPanel('sessions')"
      >
        <span class="rail-label">会话</span>
        <span class="rail-icon"><SessionIcon /></span>
      </button>
      <button
        class="rail-tab"
        :class="{ active: activePanel === 'sftp', disabled: !sftpEnabled }"
        :disabled="!sftpEnabled"
        title="SFTP"
        @click="openPanel('sftp')"
      >
        <span class="rail-label">SFTP</span>
        <span class="rail-icon"><SftpIcon /></span>
      </button>
    </div>

    <div v-if="!collapsed" class="sidebar-panel">
      <div class="panel-body">
        <template v-if="activePanel === 'sessions'">
          <section class="sec grow">
            <div
              class="tree-root"
              @dragover.prevent
              @drop="onRootDrop"
              @contextmenu="sidebarMenu"
            >
              <div v-if="rootFolders.length === 0 && rootSessions.length === 0" class="sec-empty">
                右键新建目录，或在新建会话时选择保存
              </div>
              <SidebarTreeNode
                v-for="f in rootFolders"
                :key="f.id"
                kind="folder"
                :folder="f"
                :depth="0"
              />
              <SidebarTreeNode
                v-for="p in rootSessions"
                :key="p.id"
                kind="profile"
                :profile="p"
                :depth="0"
              />
            </div>
          </section>

          <div v-if="profilesStore.error" class="sidebar-error">{{ profilesStore.error }}</div>
        </template>
        <SftpPanel v-else-if="activePanel === 'sftp'" />
      </div>
    </div>
  </div>
</template>

<style scoped>
.sidebar {
  width: 248px;
  flex-shrink: 0;
  display: flex;
  flex-direction: row;
  background: var(--bg-sidebar);
  border-right: 1px solid var(--border-divider);
  overflow: hidden;
  transition: width 0.15s ease;
}

.sidebar.collapsed {
  width: 44px;
}

.sidebar-rail {
  width: 44px;
  flex: 0 0 44px;
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 4px;
  padding: 4px;
  background: var(--bg-sidebar);
  border-right: 1px solid var(--border-divider);
}

.sidebar.collapsed .sidebar-rail {
  border-right: none;
}

.collapse-btn {
  width: 100%;
  height: 30px;
  flex-shrink: 0;
  font-size: 15px;
  color: var(--accent-blue);
  background: transparent;
  border: none;
  cursor: pointer;
}

.collapse-btn:hover {
  color: var(--accent-blue-bright);
}

.rail-tab {
  width: 36px;
  height: 92px;
  flex-shrink: 0;
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  gap: 10px;
  color: var(--text-secondary);
  background: transparent;
  border: none;
  border-radius: 4px;
  cursor: pointer;
}

.rail-tab:hover {
  background: var(--bg-hover-soft);
}

.rail-tab.active {
  background: var(--bg-selected);
  color: var(--text-primary);
}

.rail-tab.disabled {
  opacity: 0.4;
  cursor: default;
}

.rail-tab.disabled:hover {
  background: transparent;
}

.rail-label {
  writing-mode: vertical-rl;
  font-size: 12px;
  letter-spacing: 1px;
  white-space: nowrap;
}

.rail-icon {
  display: flex;
  align-items: center;
  justify-content: center;
  font-size: 15px;
}

.sidebar-panel {
  flex: 1;
  min-width: 0;
  display: flex;
  flex-direction: column;
}

.panel-body {
  flex: 1;
  min-height: 0;
  display: flex;
  flex-direction: column;
}

.sec {
  display: flex;
  flex-direction: column;
  min-height: 0;
  padding: 6px 0;
}

.sec.grow {
  flex: 1;
}

.sec-empty {
  padding: 4px 10px;
  font-size: 11px;
  color: var(--text-disabled);
}

.tree-root {
  flex: 1;
  min-height: 0;
  overflow-y: auto;
  padding-bottom: 6px;
  scrollbar-width: thin;
  scrollbar-color: rgba(121, 121, 121, 0.4) transparent;
}

/* VS Code 风格细滚动条（与终端 xterm 滚动条一致） */
.tree-root::-webkit-scrollbar {
  width: 10px;
}

.tree-root::-webkit-scrollbar-track {
  background: transparent;
}

.tree-root::-webkit-scrollbar-thumb {
  background: rgba(121, 121, 121, 0.4);
  border-radius: 5px;
}

.tree-root::-webkit-scrollbar-thumb:hover {
  background: rgba(100, 100, 100, 0.7);
}

.sidebar-error {
  padding: 4px 10px;
  font-size: 11px;
  color: var(--danger-bright);
  background: var(--bg-danger-tint);
  flex-shrink: 0;
}
</style>
