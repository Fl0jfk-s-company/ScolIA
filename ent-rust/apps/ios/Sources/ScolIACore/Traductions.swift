import Foundation

// Traduction des messages aux familles (I-015). Aide à la lecture : l'original fait foi et reste visible (« voir
// l'original »). Le serveur décide seul de ce qui est traduit ; l'appli affiche. Phrases écrites d'avance, les mêmes que
// sur le web (`ent-types/src/traduction.rs`).

public struct Traduction: Codable, Sendable, Equatable {
    public let langue: String
    /// `a_faire`, `en_cours`, `traduite`, `refusee`, `echec`, ou `inutile` en réponse à une demande.
    public let etat: String
    public let texte: String?
    public let motif: String?
    public let automatique: Bool?

    public init(langue: String, etat: String, texte: String? = nil, motif: String? = nil, automatique: Bool? = false) {
        self.langue = langue
        self.etat = etat
        self.texte = texte
        self.motif = motif
        self.automatique = automatique
    }
}

public struct LibellesTraduction: Sendable, Equatable {
    public let voirOriginal, voirTraduction, traduire, enCours, signaler: String
    init(_ voirOriginal: String, _ voirTraduction: String, _ traduire: String, _ enCours: String, _ signaler: String) {
        self.voirOriginal = voirOriginal
        self.voirTraduction = voirTraduction
        self.traduire = traduire
        self.enCours = enCours
        self.signaler = signaler
    }
}

public enum Traductions {
    public static let automatiques = 5

    /// Noms écrits dans leur langue.
    public static let langues: [(code: String, nom: String)] = [
        ("fr", "Français"),
        ("en", "English"),
        ("ar", "العربية"),
        ("es", "Español"),
        ("pt", "Português"),
        ("tr", "Türkçe"),
        ("ro", "Română"),
        ("uk", "Українська"),
        ("ru", "Русский"),
        ("zh", "中文"),
    ]

    private static let mentions: [String: String] = [
        "fr": "Traduction automatique. Seul le message d'origine fait foi.",
        "en": "Automatic translation. Only the original message is authoritative.",
        "ar": "ترجمة آلية. النص الأصلي وحده هو المعتمد.",
        "es": "Traducción automática. Solo el mensaje original es válido.",
        "pt": "Tradução automática. Só a mensagem original faz fé.",
        "tr": "Otomatik çeviri. Yalnızca asıl mesaj geçerlidir.",
        "ro": "Traducere automată. Doar mesajul original este valabil.",
        "uk": "Автоматичний переклад. Чинним є лише оригінал повідомлення.",
        "ru": "Автоматический перевод. Юридическую силу имеет только оригинал сообщения.",
        "zh": "机器翻译。仅原文有效。",
    ]
    private static let refus: [String: String] = [
        "fr": "Ce message n'est pas traduit automatiquement. Contactez l'établissement.",
        "en": "This message is not translated automatically. Please contact the school.",
        "ar": "لا تتم ترجمة هذه الرسالة آليا. يرجى الاتصال بالمؤسسة.",
        "es": "Este mensaje no se traduce automáticamente. Póngase en contacto con el centro.",
        "pt": "Esta mensagem não é traduzida automaticamente. Contacte a escola.",
        "tr": "Bu mesaj otomatik olarak çevrilmiyor. Lütfen okulla iletişime geçin.",
        "ro": "Acest mesaj nu este tradus automat. Contactați școala.",
        "uk": "Це повідомлення не перекладається автоматично. Зверніться до навчального закладу.",
        "ru": "Это сообщение не переводится автоматически. Свяжитесь с учебным заведением.",
        "zh": "此消息不进行自动翻译。请联系学校。",
    ]
    private static let documents: [String: String] = [
        "fr": "Document à lire en français ; demandez de l'aide à l'établissement.",
        "en": "Document to be read in French. Ask the school for help.",
        "ar": "وثيقة تقرأ بالفرنسية. اطلب المساعدة من المؤسسة.",
        "es": "Documento para leer en francés. Pida ayuda al centro.",
        "pt": "Documento para ler em francês. Peça ajuda à escola.",
        "tr": "Belge Fransızca okunmalıdır. Okuldan yardım isteyin.",
        "ro": "Document de citit în franceză. Cereți ajutor școlii.",
        "uk": "Документ потрібно читати французькою. Зверніться по допомогу до закладу.",
        "ru": "Документ нужно читать по-французски. Обратитесь за помощью в учебное заведение.",
        "zh": "文件须以法语阅读。请向学校寻求帮助。",
    ]
    private static let tousLibelles: [String: LibellesTraduction] = [
        "fr": LibellesTraduction("Voir l'original", "Voir la traduction", "Traduire", "Traduction en cours…", "Cette traduction est fausse"),
        "en": LibellesTraduction("See the original", "See the translation", "Translate", "Translating…", "This translation is wrong"),
        "ar": LibellesTraduction("عرض النص الأصلي", "عرض الترجمة", "ترجمة", "الترجمة جارية…", "هذه الترجمة خاطئة"),
        "es": LibellesTraduction("Ver el original", "Ver la traducción", "Traducir", "Traduciendo…", "Esta traducción es errónea"),
        "pt": LibellesTraduction("Ver o original", "Ver a tradução", "Traduzir", "A traduzir…", "Esta tradução está errada"),
        "tr": LibellesTraduction("Aslını gör", "Çeviriyi gör", "Çevir", "Çevriliyor…", "Bu çeviri yanlış"),
        "ro": LibellesTraduction("Vezi originalul", "Vezi traducerea", "Tradu", "Se traduce…", "Traducerea este greșită"),
        "uk": LibellesTraduction("Показати оригінал", "Показати переклад", "Перекласти", "Перекладаємо…", "Переклад неправильний"),
        "ru": LibellesTraduction("Показать оригинал", "Показать перевод", "Перевести", "Переводим…", "Перевод неверен"),
        "zh": LibellesTraduction("查看原文", "查看译文", "翻译", "翻译中…", "译文有误"),
    ]

    public static func mention(_ langue: String) -> String { mentions[langue] ?? mentions["fr"]! }

    public static func libelles(_ langue: String) -> LibellesTraduction { tousLibelles[langue] ?? tousLibelles["fr"]! }

    public static func nom(_ langue: String) -> String { langues.first { $0.code == langue }?.nom ?? langue }

    /// Message non traduit, dans la langue du lecteur : le motif santé n'est jamais dit.
    public static func phraseNonTraduit(_ t: Traduction) -> String {
        if t.motif == "document" { return documents[t.langue] ?? documents["fr"]! }
        if t.langue == "fr" { return "Message non traduit automatiquement : à lire tel quel." }
        return refus[t.langue] ?? refus["fr"]!
    }

    public static func droiteAGauche(_ langue: String) -> Bool { ["ar", "fa", "he", "ur"].contains(langue) }

    /// À traduire d'office : les derniers qui attendent encore (`messages` du plus ancien au plus récent).
    public static func aDemander(_ messages: [Message], deja: Set<String>) -> [String] {
        messages.reversed()
            .filter { $0.traduction.map { $0.etat == "a_faire" && $0.automatique == true } == true }
            .prefix(automatiques)
            .map(\.id)
            .filter { !deja.contains($0) }
    }

    public static func langueDe(_ preferences: [String: JSONValue]) -> String {
        if case .texte(let l)? = preferences["langue"], !l.isEmpty { return l }
        return "fr"
    }

    public static func avecLangue(_ preferences: [String: JSONValue], _ langue: String) -> [String: JSONValue] {
        var p = preferences
        p["langue"] = .texte(langue)
        return p
    }
}

extension ApiClient {
    private func cheminTraduction(_ filId: String, _ messageId: String) -> String {
        "/messages/fils/\(seg(filId))/messages/\(seg(messageId))/traduction"
    }

    public func traduireMessage(filId: String, messageId: String) async throws -> Traduction {
        try decoder(try await envoyer("POST", cheminTraduction(filId, messageId), corps: nil))
    }

    public func signalerTraduction(filId: String, messageId: String) async throws {
        _ = try await envoyer("POST", "\(cheminTraduction(filId, messageId))/signaler", corps: nil)
    }

    /// Décodage et encodage bruts : les clés (`courrier_papier`…) repartent telles qu'elles sont arrivées.
    public func mesPreferencesContact() async throws -> [String: JSONValue] {
        try decoder(try await getBrut("/dossier/moi/preferences"), brut: true)
    }

    public func definirMesPreferencesContact(_ preferences: [String: JSONValue]) async throws -> [String: JSONValue] {
        try decoder(try await envoyer("PUT", "/dossier/moi/preferences", corps: try JSONEncoder().encode(preferences)), brut: true)
    }
}
