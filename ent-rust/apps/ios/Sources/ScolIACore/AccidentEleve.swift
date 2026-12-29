import Foundation

// « Déclarer un accident » (socle 34) : la saisie sur le vif. Miroir d'`AccidentEleve.kt`. Le serveur décide de tout (module
// santé ouvert, droit, élève visible) ; corriger, annuler, déclarer à l'assurance et exporter restent sur le web. Données de
// santé : jamais de cache hors ligne ni d'envoi différé.

public extension Module {
    static let accidentEleve = Module(id: "accident_eleve", titre: "Déclarer un accident", ordre: 231, symbole: "cross.case")
}

public struct EleveCherche: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let nom: String
    public let prenom: String
    public let classe: String?
    public init(id: String, nom: String, prenom: String, classe: String? = nil) {
        self.id = id; self.nom = nom; self.prenom = prenom; self.classe = classe
    }
}

/// Corps de `POST /sante/accidents`. La déclaration à l'assurance part toujours « à faire » : elle se suit au bureau.
public struct SaisieAccident: Encodable, Equatable, Sendable {
    public let eleveId: String
    public let survenuLe: String
    public let lieu: String
    public let circonstances: String
    public let soins: [String]
    public let temoins: String
    public let suite: String
    public let complement: String
    public let declaration: String

    public init(eleveId: String, survenuLe: String, lieu: String, circonstances: String, soins: [String], temoins: String, suite: String, complement: String, declaration: String = "a_faire") {
        self.eleveId = eleveId; self.survenuLe = survenuLe; self.lieu = lieu; self.circonstances = circonstances
        self.soins = soins; self.temoins = temoins; self.suite = suite; self.complement = complement; self.declaration = declaration
    }

    enum CodingKeys: String, CodingKey {
        case eleveId = "eleve_id", survenuLe = "survenu_le", lieu, circonstances, soins, temoins, suite, complement, declaration
    }
}

public extension ApiClient {
    func chercherEleves(_ recherche: String) async throws -> [EleveCherche] {
        try await get("/eleves/search?q=\(seg(recherche.trimmingCharacters(in: .whitespacesAndNewlines)))")
    }

    /// Rend `true` si la fiche avait déjà été reçue par un premier envoi dont la réponse s'est perdue.
    @discardableResult
    func declarerAccident(_ corps: SaisieAccident, cle: String? = nil) async throws -> Bool {
        do {
            _ = try await envoyer("POST", "/sante/accidents", corps: try Self.encodeur.encode(corps), cle: cle)
            return false
        } catch let e as ErreurApi where e.code == AccidentEleve.codeDejaRecue {
            return true
        }
    }
}

public enum AccidentEleve {
    public static let declaration = DeclarationModule(.accidentEleve) { c in
        c.profil == .personnel && (c.a("sante.registre.saisir") || c.a("sante.premiers_secours") || c.a("sante.module.gerer"))
    }

    public static let soins: [(String, String)] = [
        ("surveillance", "Surveillance"),
        ("desinfection_pansement", "Désinfection, pansement"),
        ("froid", "Application de froid"),
        ("immobilisation", "Immobilisation"),
        ("position_attente", "Mise en position d'attente"),
        ("appel_15", "Appel du 15"),
        ("secours_sur_place", "Secours venus sur place"),
        ("aucun", "Aucun soin"),
    ]
    public static let suites: [(String, String)] = [
        ("a_preciser", "À préciser"),
        ("en_classe", "Retour en classe"),
        ("retour_domicile", "Retour au domicile"),
        ("medecin", "Consultation médicale"),
        ("hopital", "Hôpital"),
    ]

    public static let rappel = "N'écrivez aucun diagnostic : les faits seulement. En cas d'urgence, appelez d'abord le 15."
    public static let surLeWeb = "La déclaration à l'assurance, les corrections et le registre se suivent sur le web."
    public static let envoye = "Accident enregistré au registre."
    public static let messageCoupure = "La fiche n'est peut-être pas partie. Réessayez : elle ne sera pas enregistrée deux fois."

    public static let dejaRecue = "La fiche avait déjà été reçue au premier envoi : ne la saisissez pas une seconde fois. Vérifiez-la dans le registre, sur le web."
    /// Refus du serveur à un second envoi de la même clé : les réponses de santé ne sont jamais rejouées.
    static let codeDejaRecue = "idempotence.non_rejouable"

    private static func format(_ modele: String) -> DateFormatter {
        let f = DateFormatter()
        f.locale = Locale(identifier: "fr_FR_POSIX")
        f.calendar = Calendar(identifier: .gregorian)
        f.timeZone = TimeZone(identifier: "Europe/Paris")
        f.dateFormat = modele
        f.isLenient = false
        return f
    }

    public static func jour(_ maintenant: Date) -> String { format("dd/MM/yyyy").string(from: maintenant) }
    public static func heure(_ maintenant: Date) -> String { format("HH:mm").string(from: maintenant) }

    private static func date(_ jour: String, _ heure: String) -> Date? {
        let saisie = "\(jour.trimmingCharacters(in: .whitespaces)) \(heure.trimmingCharacters(in: .whitespaces))"
        let f = format("dd/MM/yyyy HH:mm")
        // Une relecture identique écarte les dates arrangées (31/02) et les formats approchants.
        guard let d = f.date(from: saisie), f.string(from: d) == saisie else { return nil }
        return d
    }

    /// Instant UTC (ISO) d'une date « 28/12/2026 » et d'une heure « 14:05 » de Paris ; `nil` si illisible.
    public static func instant(_ jour: String, _ heure: String) -> String? {
        date(jour, heure).map { ISO8601DateFormatter().string(from: $0) }
    }

    /// Mêmes bornes que le serveur ; `nil` si la saisie est bonne.
    public static func erreur(eleveId: String?, jour: String, heure: String, lieu: String, circonstances: String, temoins: String, complement: String, maintenant: Date) -> String? {
        if eleveId == nil { return "Choisissez l'élève." }
        guard let quand = date(jour, heure) else { return "Indiquez la date (JJ/MM/AAAA) et l'heure (HH:MM)." }
        if quand > maintenant.addingTimeInterval(300) { return "La date de l'accident est dans le futur." }
        let l = lieu.trimmingCharacters(in: .whitespacesAndNewlines)
        if !(2...120).contains(l.unicodeScalars.count) || l.contains("\n") { return "Lieu : 2 à 120 caractères, sur une ligne." }
        if !(5...2000).contains(circonstances.trimmingCharacters(in: .whitespacesAndNewlines).unicodeScalars.count) { return "Circonstances : 5 à 2000 caractères." }
        if temoins.unicodeScalars.count > 500 { return "Témoins : 500 caractères au plus." }
        if complement.unicodeScalars.count > 1000 { return "Complément : 1000 caractères au plus." }
        return nil
    }

    public static func intention(_ c: SaisieAccident) -> String {
        "accident:\(c.eleveId):\(c.survenuLe):\(c.lieu)|\(c.circonstances)|\(c.suite)|\(c.soins.joined(separator: ","))|\(c.temoins)|\(c.complement)"
    }

    public static func nomComplet(_ e: EleveCherche) -> String {
        ["\(e.prenom) \(e.nom)", e.classe].compactMap { $0 }.joined(separator: " · ")
    }
}
