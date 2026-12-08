export default class ClientSettings {
    constructor(pageSize: number, autoViewNewMessages: boolean = false, darkMode: string = "follow", invertEmailColors: boolean = true) {
        this.pageSize = pageSize;
        this.autoViewNewMessages = autoViewNewMessages;
        this.darkMode = darkMode;
        this.invertEmailColors = invertEmailColors;
    }

    pageSize: number;
    autoViewNewMessages: boolean;
    darkMode: string;
    invertEmailColors: boolean;
}
