<template>
    <div class="vfillpanel fill">
        <div v-if="!message" class="fill nodetails centrecontents">
            <div>No message selected.</div>
        </div>
        <div v-else-if="message.spamScore == null" class="fill nodetails centrecontents">
            <div>
                <p>This message was not scored by the bundled spam scanner.</p>
                <p>Enable spam scoring in Settings and ensure the bundled runtime is present.</p>
            </div>
        </div>
        <div v-else class="spamreport pad">
            <el-alert :type="message.isSpam ? 'error' : 'success'"
                      :title="message.isSpam ? 'This message was classified as spam' : 'This message was classified as not spam'"
                      :closable="false"
                      show-icon />

            <el-descriptions :column="2" border class="spamsummary">
                <el-descriptions-item label="Score">{{ formatScore(message.spamScore) }}</el-descriptions-item>
                <el-descriptions-item label="Spam threshold">{{ formatScore(message.spamThreshold) }}</el-descriptions-item>
                <el-descriptions-item label="Result">{{ message.isSpam ? "Spam" : "Not spam" }}</el-descriptions-item>
                <el-descriptions-item label="Action">{{ message.spamAction || "-" }}</el-descriptions-item>
                <el-descriptions-item label="Symbols triggered">{{ symbolRows.length }}</el-descriptions-item>
            </el-descriptions>

            <h3>Triggered symbols</h3>
            <el-table :data="symbolRows" stripe empty-text="No symbols were triggered">
                <el-table-column type="index" label="#" width="60" />
                <el-table-column prop="name" label="Symbol" min-width="180" />
                <el-table-column prop="score" label="Score" width="90" align="right">
                    <template #default="scope">
                        <span :class="scope.row.score < 0 ? 'negative-score' : ''">{{ formatScore(scope.row.score) }}</span>
                    </template>
                </el-table-column>
                <el-table-column prop="description" label="Description" min-width="220" show-overflow-tooltip />
            </el-table>
        </div>
    </div>
</template>
<script lang="ts">
    import { Component, Prop, Vue, toNative } from "vue-facing-decorator";
    import Message from "../ApiClient/Message";

    interface SymbolRow {
        name: string;
        score: number;
        description?: string;
    }

    @Component
    class MessageSpamAnalysis extends Vue {

        @Prop({ default: null })
        message: Message | null | undefined;

        get symbolRows(): SymbolRow[] {
            const symbols = this.message?.spamSymbols;
            if (symbols && symbols.length > 0) {
                return [...symbols].sort((a, b) => b.score - a.score || a.name.localeCompare(b.name));
            }
            return (this.message?.spamRules ?? []).map(name => ({ name, score: 0, description: "" }));
        }

        formatScore(value: number | null | undefined): string {
            return value == null ? "-" : value.toFixed(1);
        }
    }

    export default toNative(MessageSpamAnalysis);
</script>
<style scoped>
    .spamsummary {
        margin-top: 16px;
    }

    h3 {
        margin-top: 20px;
    }

    .negative-score {
        color: var(--el-color-success);
    }
</style>
