<template>
    <div class="vfillpanel fill">
        <div v-if="!message" class="fill nodetails centrecontents">
            <div>No message selected.</div>
        </div>
        <div v-else-if="spamData.status === 'pending' || spamData.status === 'notAnalyzed'" class="fill nodetails centrecontents">
            <el-icon class="is-loading"><Loading /></el-icon>
            <span>Analysis in progress...</span>
        </div>
        <div v-else-if="spamData.score == null" class="fill nodetails centrecontents">
            <div>
                <p v-if="spamData.status === 'disabled'">Spam scoring is disabled in Settings.</p>
                <p v-else-if="spamData.status === 'skipped'">Spam scoring is unavailable because the bundled runtime is missing.</p>
                <p v-else-if="spamData.status === 'failed'">Spam scoring failed for this message.</p>
                <p v-else>This message was not scored by the bundled spam scanner.</p>
            </div>
        </div>
        <div v-else class="spamreport pad">
            <el-alert :type="spamData.isSpam ? 'error' : 'success'"
                      :title="spamData.isSpam ? 'This message was classified as spam' : 'This message was classified as not spam'"
                      :closable="false"
                      show-icon />

            <div class="score-meter">
                <div class="score-meter-header">
                    <span>Score <strong>{{ formatScore(spamData.score) }}</strong></span>
                    <span v-if="spamData.threshold != null">Spam threshold <strong>{{ formatScore(spamData.threshold) }}</strong></span>
                </div>
                <div class="score-meter-track-wrap">
                    <div class="score-meter-marker-label" :style="{ left: scorePercent + '%' }">
                        {{ formatScore(spamData.score) }}
                    </div>
                    <div class="score-meter-track" :style="{ background: meterGradient }">
                        <div v-for="threshold in meterThresholds"
                             :key="threshold.name + '-tick'"
                             class="score-meter-tick"
                             :style="{ left: threshold.percent + '%', background: threshold.color }"></div>
                        <div class="score-meter-marker" :style="{ left: scorePercent + '%' }"></div>
                    </div>
                    <div class="score-meter-axis">
                        <span>0</span>
                        <span>{{ formatScore(meterMax) }}</span>
                    </div>
                </div>
                <div class="score-meter-legend" v-if="meterThresholds.length > 0">
                    <span v-for="threshold in meterThresholds" :key="threshold.name" class="score-meter-legend-item">
                        <i class="score-meter-dot" :style="{ background: threshold.color }"></i>
                        {{ threshold.name }} {{ formatScore(threshold.value) }}
                    </span>
                </div>
            </div>

            <el-descriptions :column="2" border class="spamsummary">
                <el-descriptions-item label="Score">{{ formatScore(spamData.score) }}</el-descriptions-item>
                <el-descriptions-item label="Spam threshold">{{ formatScore(spamData.threshold) }}</el-descriptions-item>
                <el-descriptions-item label="Result">{{ spamData.isSpam ? "Spam" : "Not spam" }}</el-descriptions-item>
                <el-descriptions-item label="Action">{{ spamData.action || "-" }}</el-descriptions-item>
                <el-descriptions-item label="Symbols triggered">{{ symbolRows.length }}</el-descriptions-item>
            </el-descriptions>

            <h3>Triggered symbols</h3>
            <el-table :data="symbolRows" stripe empty-text="No symbols were triggered">
                <el-table-column type="index" label="#" width="60" />
                <el-table-column prop="name" label="Symbol" min-width="170" />
                <el-table-column prop="score" label="Score" width="90" align="right">
                    <template #default="scope">
                        <span :class="scope.row.score < 0 ? 'negative-score' : ''">{{ formatScore(scope.row.score) }}</span>
                    </template>
                </el-table-column>
                <el-table-column prop="description" label="Description" min-width="220" />
            </el-table>
        </div>
    </div>
</template>
<script lang="ts">
    import { Component, Prop, Vue, toNative } from "vue-facing-decorator";
    import Message from "../ApiClient/Message";
    import type { MessageAnalysisDetails } from "../ApiClient/MessageAnalysis";

    interface SymbolRow {
        name: string;
        score: number;
        description?: string;
    }

    interface ThresholdMarker {
        name: string;
        value: number;
        percent: number;
        color: string;
    }

    interface SpamView {
        status: string;
        score: number | null;
        threshold: number | null;
        thresholds: Record<string, number>;
        isSpam: boolean | null;
        action: string;
        rules: string[];
        symbols: SymbolRow[];
    }

    @Component
    class MessageSpamAnalysis extends Vue {

        @Prop({ default: null })
        message: Message | null | undefined;

        @Prop({ default: null })
        analysis: MessageAnalysisDetails | null | undefined;

        get spamData(): SpamView {
            const check = this.analysis?.checks?.spam;
            if (check) {
                const symbols = (check.symbols ?? []).map(s => ({
                    name: s.name,
                    score: s.score,
                    description: s.description
                }));
                const rules = check.rules ?? [];
                return {
                    status: check.status,
                    score: check.score ?? null,
                    threshold: check.threshold ?? null,
                    thresholds: check.thresholds ?? {},
                    isSpam: check.isSpam ?? null,
                    action: check.action ?? "",
                    rules,
                    symbols: symbols.length > 0 ? symbols : rules.map(name => ({ name, score: 0, description: "" }))
                };
            }

            if (this.message?.spamScore != null) {
                const symbols = (this.message.spamSymbols ?? []).map(s => ({
                    name: s.name,
                    score: s.score,
                    description: s.description
                }));
                const rules = this.message.spamRules ?? [];
                return {
                    status: "complete",
                    score: this.message.spamScore,
                    threshold: this.message.spamThreshold ?? null,
                    thresholds: this.message.spamThresholds ?? {},
                    isSpam: this.message.isSpam ?? null,
                    action: this.message.spamAction ?? "",
                    rules,
                    symbols: symbols.length > 0 ? symbols : rules.map(name => ({ name, score: 0, description: "" }))
                };
            }

            const analysisStatus = this.analysis?.status;
            const status = analysisStatus === "pending" || analysisStatus === "notAnalyzed"
                ? "pending"
                : (analysisStatus === "complete" ? "skipped" : (analysisStatus ?? "notAnalyzed"));
            return {
                status: check?.status ?? status,
                score: null,
                threshold: null,
                thresholds: {},
                isSpam: null,
                action: "",
                rules: [],
                symbols: []
            };
        }

        get symbolRows(): SymbolRow[] {
            return [...this.spamData.symbols].sort((a, b) => b.score - a.score || a.name.localeCompare(b.name));
        }

        get thresholds(): Record<string, number> {
            const raw = this.spamData.thresholds;
            if (raw && Object.keys(raw).length > 0) {
                return raw;
            }
            if (this.spamData.threshold != null) {
                return { "add header": this.spamData.threshold };
            }
            return {};
        }

        get meterMax(): number {
            const values = [
                this.spamData.score ?? 0,
                ...Object.values(this.thresholds).filter(value => typeof value === "number" && Number.isFinite(value)),
            ];
            return Math.max(...values, 1) * 1.15;
        }

        get scorePercent(): number {
            const score = this.spamData.score ?? 0;
            return Math.min(100, Math.max(0, (score / this.meterMax) * 100));
        }

        get meterThresholds(): ThresholdMarker[] {
            return Object.entries(this.thresholds)
                .filter(([, value]) => typeof value === "number" && Number.isFinite(value) && value > 0)
                .sort((a, b) => a[1] - b[1])
                .map(([name, value]) => ({
                    name,
                    value,
                    percent: Math.min(100, Math.max(0, (value / this.meterMax) * 100)),
                    color: this.thresholdColor(name),
                }));
        }

        get meterGradient(): string {
            const stops = this.meterThresholds;
            if (stops.length === 0) {
                return "#e5e7eb";
            }

            const parts = [`#67c23a 0%`, `#67c23a ${stops[0].percent}%`];
            for (let i = 0; i < stops.length; i++) {
                const start = stops[i].percent;
                const end = i + 1 < stops.length ? stops[i + 1].percent : 100;
                parts.push(`${stops[i].color} ${start}%`, `${stops[i].color} ${end}%`);
            }
            return `linear-gradient(to right, ${parts.join(", ")})`;
        }

        thresholdColor(name: string): string {
            const key = name.toLowerCase();
            if (key.includes("reject")) {
                return "#c45656";
            }
            if (key.includes("add header") || key.includes("rewrite")) {
                return "#f56c6c";
            }
            if (key.includes("greylist")) {
                return "#e6a23c";
            }
            return "#409eff";
        }

        formatScore(value: number | null | undefined): string {
            return value == null ? "-" : value.toFixed(1);
        }
    }

    export default toNative(MessageSpamAnalysis);
</script>
<style scoped>
    .spamreport {
        width: 100%;
        box-sizing: border-box;
    }

    .spamsummary {
        margin-top: 16px;
        width: 100%;
    }

    .spamsummary :deep(.el-descriptions__table) {
        width: 100%;
    }

    .spamreport :deep(.el-table) {
        width: 100%;
    }

    .spamreport :deep(.el-table .cell) {
        white-space: normal;
        word-break: break-word;
    }

    .score-meter {
        margin-top: 16px;
    }

    .score-meter-header {
        display: flex;
        justify-content: space-between;
        gap: 12px;
        font-size: 13px;
        color: var(--el-text-color-secondary);
        margin-bottom: 18px;
    }

    .score-meter-header strong {
        color: var(--el-text-color-primary);
    }

    .score-meter-track-wrap {
        position: relative;
        padding-top: 18px;
    }

    .score-meter-track {
        position: relative;
        height: 14px;
        border-radius: 7px;
        overflow: visible;
    }

    .score-meter-marker {
        position: absolute;
        top: -5px;
        width: 4px;
        height: 24px;
        margin-left: -2px;
        border-radius: 2px;
        background: var(--el-text-color-primary);
        box-shadow: 0 0 0 2px var(--el-bg-color);
        z-index: 2;
    }

    .score-meter-tick {
        position: absolute;
        top: -3px;
        width: 2px;
        height: 20px;
        margin-left: -1px;
        opacity: 0.9;
        z-index: 1;
    }

    .score-meter-axis {
        display: flex;
        justify-content: space-between;
        margin-top: 4px;
        font-size: 11px;
        color: var(--el-text-color-secondary);
    }

    .score-meter-marker-label {
        position: absolute;
        top: 0;
        transform: translateX(-50%);
        font-size: 12px;
        font-weight: 600;
        color: var(--el-text-color-primary);
        white-space: nowrap;
    }

    .score-meter-legend {
        display: flex;
        flex-wrap: wrap;
        gap: 6px 16px;
        margin-top: 10px;
        font-size: 12px;
        color: var(--el-text-color-secondary);
    }

    .score-meter-legend-item {
        display: inline-flex;
        align-items: center;
        gap: 5px;
    }

    .score-meter-dot {
        display: inline-block;
        width: 9px;
        height: 9px;
        border-radius: 50%;
    }

    h3 {
        margin-top: 20px;
    }

    .negative-score {
        color: var(--el-color-success);
    }
</style>
