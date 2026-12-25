<template>
    <el-container class="fill hfillpanel">
        <el-header height="35" style="display:flex; flex-wrap:wrap; align-items: end; column-gap: 12px;">
            <div style="flex: 0 0 content">
                <a href="https://github.com/smtp4dev/smtp4dev/" target="_blank">

                    <UseDark v-slot="{ isDark }">
                        <img height="35" :src="isDark ? './logo-dark.png' : './logo.png'" class="logo" alt="smtp4dev" />
                    </UseDark>
                </a>
            </div>

            <VersionInfo style="flex: 1 1 content; align-self: center;"></VersionInfo>

            <UseDark v-slot="{ isDark, toggleDark }">
                <el-button style="font-size: 1.7em; padding: 6px;" circle :icon="isDark ? 'sunny' : 'moon'" @click="toggleDark()" />
            </UseDark>

            <hubconnstatus style="flex: 1 1 content" :connection="connection"></hubconnstatus>
            <serverstatus style="flex: 0 1 content" :connection="connection" v-on:showsettings="showSettings(true)">
            </serverstatus>
            <el-dropdown style="flex: 0 0 content;" trigger="click" @command="handleMenuCommand">
                <el-button style="font-size: 1.7em; padding: 6px;" circle icon="more" />

                <template #dropdown>
                    <el-dropdown-menu>
                        <el-dropdown-item icon="Connection" command="api">API</el-dropdown-item>
                        <el-dropdown-item icon="QuestionFilled" command="help">Help</el-dropdown-item>
                        <el-dropdown-item icon="Service" command="issues">Issues</el-dropdown-item>
                    </el-dropdown-menu>
                </template>
            </el-dropdown>
        </el-header>
        <settingsdialog v-model="settingsVisible" :connection="connection" v-on:closed="showSettings(false)" />
        <el-main class="fill vfillpanel">
            <el-tabs id="maintabs" class="fill" v-model="activeTabId" type="border-card">
                <el-tab-pane label="Messages" name="messages" class="vfillpanel">
                    <template #label>
                        <span>
                            <el-icon><message /></el-icon> Messages
                        </span>
                    </template>

                    <splitpanes class="default-theme fill" @resize="messageListPaneSize = $event[0].size">

                        <pane class="hfillpanel" :size="messageListPaneSize">
                            <messagelist class="fill" @selected-message-changed="selectedMessageChanged"
                                         :connection="connection" />
                        </pane>
                        <pane class="hfillpanel" :size="100 - messageListPaneSize">
                            <messageview class="fill" :connection="connection" v-bind:message-summary="selectedMessage" />
                        </pane>
                    </splitpanes>
                </el-tab-pane>

                <el-tab-pane v-if="isAdmin" label="Sessions" name="sessions" class="vfillpanel">
                    <template #label>
                        <span>
                            <el-icon><monitor /></el-icon> Sessions
                        </span>
                    </template>


                    <splitpanes class="default-theme fill" @resize="sessionListPaneSize = $event[0].size">

                        <pane class="vfillpanel" :size="sessionListPaneSize">
                            <sessionlist class="fill" @selected-session-changed="selectedSessionChanged"
                                         :connection="connection" />
                        </pane>

                        <pane class="vfillpanel" :size="100 - sessionListPaneSize">
                            <sessionview class="fill" v-bind:session-summary="selectedSession" />
                        </pane>
                    </splitpanes>
                </el-tab-pane>

                <el-tab-pane v-if="isAdmin" label="Server Log" name="serverlog" class="vfillpanel">
                    <template #label>
                        <span>
                            <el-icon><document /></el-icon> Server Log
                        </span>
                    </template>
                    <serverlog class="fill" :connection="connection" />
                </el-tab-pane>
            </el-tabs>
        </el-main>
    </el-container>
</template>


<script lang="ts">


    import { UseDark } from '@vueuse/components'

    import { Component, Vue, toNative } from "vue-facing-decorator";
    import MessageSummary from "../../ApiClient/MessageSummary";
    import SessionSummary from "../../ApiClient/SessionSummary";
    import MessageList from "@/components/messagelist.vue";
    import MessageView from "@/components/messageview.vue";
    import SessionList from "@/components/sessionlist.vue";
    import SessionView from "@/components/sessionview.vue";
    import ServerLog from "@/components/serverlog.vue";
    import VersionInfo from "@/components/versionInfo.vue";
    import HubConnectionManager from "@/HubConnectionManager";
    import ServerStatus from "@/components/serverstatus.vue";
    import SettingsDialog from "@/components/settingsdialog.vue";
    import HubConnectionStatus from "@/components/hubconnectionstatus.vue";
    import { Splitpanes, Pane } from 'splitpanes';
    import 'splitpanes/dist/splitpanes.css';
    import { ElIcon } from "element-plus";
    import { Watch } from "vue-facing-decorator";

    @Component({
        components: {
            messagelist: MessageList,
            messageview: MessageView,
            sessionlist: SessionList,
            sessionview: SessionView,
            serverlog: ServerLog,
            hubconnstatus: HubConnectionStatus,
            serverstatus: ServerStatus,
            settingsdialog: SettingsDialog,
            splitpanes: Splitpanes,
            pane: Pane,
            VersionInfo,
            UseDark
        }
    })
    class Home extends Vue {
        activeTabId = "messages";
        selectedMessage: MessageSummary | null = null;
        selectedSession: SessionSummary | null = null;
        suppressRouteUpdate = false;

        connection: HubConnectionManager | null = null;

        settingsVisible: boolean = false;

        // Null until the server has answered, so that admin-only parts don't flash up for other users.
        isAdmin: boolean | null = null;

        async refreshAccess() {
            try {
                this.isAdmin = (await this.connection!.getServer()).currentUserIsAdmin;
            } catch {
                // Keep the last known state. This runs again when the connection is established.
                return;
            }

            this.leaveAdminPages();
        }

        leaveAdminPages(): boolean {
            const path = this.$route.path;
            if (this.isAdmin === false && (path.startsWith('/sessions') || path.startsWith('/serverlog'))) {
                this.$router.replace({ path: '/messages' });
                return true;
            }

            return false;
        }

        showSettings(visible: boolean) {
            this.settingsVisible = visible;
        }

        handleMenuCommand(command: string) {
            switch (command) {
                case "api":
                    window.open("/api");
                    break;
                case "help":
                    window.open("https://github.com/smtp4dev/smtp4dev/blob/master/docs/README.md");
                    break;
                case "issues":
                    window.open("https://github.com/smtp4dev/smtp4dev/issues");
                    break;

                default:
                    break;
            }
        }

        selectedMessageChanged(selectedMessage: MessageSummary | null) {
            this.selectedMessage = selectedMessage;
        }


        selectedSessionChanged(selectedSession: SessionSummary | null) {
            this.selectedSession = selectedSession;
            
            // Update URL when session is selected
            if (!this.suppressRouteUpdate && this.activeTabId === 'sessions') {
                if (selectedSession) {
                    this.$router.push({ path: `/sessions/session/${selectedSession.id}` });
                } else {
                    this.$router.push({ path: '/sessions' });
                }
            }
        }

        @Watch("activeTabId")
        onActiveTabChanged(newTab: string) {
            // Update URL when tab changes
            if (!this.suppressRouteUpdate) {
                switch (newTab) {
                    case 'messages':
                        if (this.selectedMessage) {
                            // If a message is selected, let messagelist component handle the specific route
                            // But we need to ensure we navigate to messages first
                            if (!this.$route.path.startsWith('/messages/')) {
                                this.$router.push({ path: '/messages' });
                            }
                        } else {
                            // Navigate to base messages route if no message selected
                            if (!this.$route.path.startsWith('/messages')) {
                                this.$router.push({ path: '/messages' });
                            }
                        }
                        break;
                    case 'sessions':
                        if (this.selectedSession) {
                            this.$router.push({ path: `/sessions/session/${this.selectedSession.id}` });
                        } else {
                            // Don't override a more specific route with a less specific one
                            // This prevents clearing the session ID from the URL when the session
                            // hasn't been loaded yet on initial page load
                            if (!this.$route.path.startsWith('/sessions/session/')) {
                                this.$router.push({ path: '/sessions' });
                            }
                        }
                        break;
                    case 'serverlog':
                        this.$router.push({ path: '/serverlog' });
                        break;
                }
            }
        }

        @Watch("$route")
        onRouteChanged() {
            // Before the tab changes, because a tab change updates the route too.
            if (this.leaveAdminPages()) {
                return;
            }

            // Update active tab based on route
            const path = this.$route.path;
            this.suppressRouteUpdate = true;
            
            if (path.startsWith('/messages') || path === '/') {
                this.activeTabId = 'messages';
            } else if (path.startsWith('/sessions')) {
                this.activeTabId = 'sessions';
            } else if (path.startsWith('/serverlog')) {
                this.activeTabId = 'serverlog';
            }
            
            this.suppressRouteUpdate = false;
        }

        get messageListPaneSize(): number {

            var storedValue = window.localStorage.getItem("messagelist-panelsize");
            if (storedValue) {
                return Number(storedValue);
            }

            return 40;
        }

        set messageListPaneSize(value: number) {
            window.localStorage.setItem("messagelist-panelsize", value.toString());
        }

        get sessionListPaneSize(): number {

            var storedValue = window.localStorage.getItem("sessionlist-panelsize");
            if (storedValue) {
                return Number(storedValue);
            }

            return 40;
        }

        set sessionListPaneSize(value: number) {
            window.localStorage.setItem("sessionlist-panelsize", value.toString());
        }

        async mounted() {
            this.connection = new HubConnectionManager("hubs/notifications")
            this.connection.onServerChanged(() => this.refreshAccess());
            this.connection.start();
            this.refreshAccess();
            
            // Initialize tab from route on mount BEFORE data loads
            this.onRouteChanged();
        }

        destroyed() {
            if (this.connection) {
                this.connection.stop();
            }
        }

    }

    export default toNative(Home);
</script>
