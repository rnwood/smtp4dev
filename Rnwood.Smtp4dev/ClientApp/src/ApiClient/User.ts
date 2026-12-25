
export default class User {
    username: string;
    password: string;
    defaultMailbox: string;
    isAdmin: boolean;
 
    constructor(username: string, password: string, defaultMailbox: string, isAdmin: boolean = false) {
         
        this.username = username;
        this.password = password;
        this.defaultMailbox = defaultMailbox;
        this.isAdmin = isAdmin;
    }


}
