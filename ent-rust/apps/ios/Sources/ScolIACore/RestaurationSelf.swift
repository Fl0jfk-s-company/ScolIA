import Foundation

// Restauration (socle 40, lot R10), miroir de `RestaurationSelf.kt` : QR du jour de l'élève, self avec ou sans réseau et
// « Mon repas au self » du personnel. Routes `GET /repas/qr`, `GET /repas/self/liste-secours`, `POST /repas/self/geste`,
// `GET/POST /repas/mon-repas`, `POST /repas/mon-repas/{id}/annuler`. Le serveur reste juge : sans réseau, l'appli montre
// ce que dit la liste du jour, garde le passage avec son heure puis l'envoie. La liste ne porte ni photo, ni motif, ni
// argent ; elle est effacée à la fin du jour. Un élève protégé n'est jamais nommé.
// Le cœur est en Foundation pur : le calcul SHA-256 est fourni par l'interface (`hacher`).

public struct QrRepas: Codable, Equatable, Sendable {
    public let jour: String
    public let charge: String
}

public struct ServiceSelf: Codable, Equatable, Sendable, Identifiable {
    public var id: String { kind }
    public let kind: String
    public let libelle: String
}

public struct EleveSelf: Codable, Equatable, Sendable, Identifiable {
    public var id: String { eleveId }
    public let eleveId: String
    public let nom: String?
    public let prenom: String?
    public let classe: String?
    public let empreintes: [String]
    /// Service → `du`, `non_du` ou `rien`.
    public let droits: [String: String]
    public let consignes: [String]
    public init(eleveId: String, nom: String? = nil, prenom: String? = nil, classe: String? = nil, empreintes: [String] = [], droits: [String: String] = [:], consignes: [String] = []) {
        self.eleveId = eleveId; self.nom = nom; self.prenom = prenom; self.classe = classe
        self.empreintes = empreintes; self.droits = droits; self.consignes = consignes
    }
}

public struct ListeSelf: Codable, Equatable, Sendable {
    public let etablissementId: String
    public let jour: String
    public let expireLe: String
    public let servirHorsDroit: Bool
    /// `disponibles`, `sante_desactivee` ou `indisponibles`.
    public let consignes: String
    public let services: [ServiceSelf]
    public let eleves: [EleveSelf]
    public init(etablissementId: String, jour: String, expireLe: String, servirHorsDroit: Bool, consignes: String, services: [ServiceSelf] = [], eleves: [EleveSelf] = []) {
        self.etablissementId = etablissementId; self.jour = jour; self.expireLe = expireLe; self.servirHorsDroit = servirHorsDroit
        self.consignes = consignes; self.services = services; self.eleves = eleves
    }
}

/// Un passage pas encore accepté ; `id` sert de clé d'idempotence, `a` est l'heure du geste (UTC).
public struct GesteSelf: Codable, Equatable, Sendable {
    public let id: String
    public let kind: String
    public let a: String
    public let badge: String?
    public let eleveId: String?
    public init(id: String, kind: String, a: String, badge: String? = nil, eleveId: String? = nil) {
        self.id = id; self.kind = kind; self.a = a; self.badge = badge; self.eleveId = eleveId
    }
}

struct CorpsGesteSelf: Encodable {
    let badge: String?
    let eleveId: String?
    let kind: String
    let a: String
}

public struct ResultatGesteSelf: Decodable, Equatable, Sendable {
    public let enregistre: Bool
    public let verte: Bool
    public let raisons: [String]
    public let nom: String?
    public let prenom: String?
}

public struct MonRepas: Decodable, Equatable, Sendable {
    public let jour: String
    public let activiteId: String
    public let service: String
    public let reservationId: String?
    public let servi: Bool
    public let peutReserver: Bool
    public let peutAnnuler: Bool
}

struct ReserverMonRepas: Encodable {
    let activiteId: String
    let jour: String
}

/// Ce que l'appli peut dire sans le serveur.
public struct VerdictSelf: Equatable, Sendable {
    public let vert: Bool
    public let titre: String
    public let message: String
    public let consignes: [String]
    public static func indication(_ titre: String, _ message: String) -> VerdictSelf {
        VerdictSelf(vert: false, titre: titre, message: message, consignes: [])
    }
}

public struct EnvoiGestes: Equatable, Sendable {
    public let envoyes: Int
    public let refuses: Int
    public let restants: Int
    public let motif: String?
    public let dernier: ResultatGesteSelf?
}

/// Passages gardés (logique pure) ; la persistance chiffrée est celle de l'application.
public final class JournalSelf: @unchecked Sendable {
    private var liste: [GesteSelf] = []
    private let verrou = NSLock()
    public init() {}

    public func noter(_ g: GesteSelf) {
        verrou.lock(); defer { verrou.unlock() }
        liste.append(g)
    }

    public func retirer(_ g: GesteSelf) {
        verrou.lock(); defer { verrou.unlock() }
        liste.removeAll { $0.id == g.id }
    }

    public func enAttente() -> [GesteSelf] {
        verrou.lock(); defer { verrou.unlock() }
        return liste
    }

    /// Écarte les gestes que le serveur n'accepte plus (48 h). Rend leur nombre.
    public func purgerAnciens(_ maintenant: Date) -> Int {
        verrou.lock(); defer { verrou.unlock() }
        let limite = maintenant.addingTimeInterval(-SelfRestauration.validiteGeste)
        let f = ISO8601DateFormatter()
        let avant = liste.count
        liste = liste.filter { g in f.date(from: g.a).map { $0 > limite } ?? false }
        return avant - liste.count
    }

    public func vider() {
        verrou.lock(); defer { verrou.unlock() }
        liste = []
    }

    public func exporter() throws -> Data { try JSONEncoder().encode(enAttente()) }

    public func importer(_ data: Data) throws {
        let l = try JSONDecoder().decode([GesteSelf].self, from: data)
        verrou.lock(); defer { verrou.unlock() }
        liste = l
    }
}

public extension Module {
    static let selfRestauration = Module(id: "selfRestauration", titre: "Self", ordre: 214, symbole: "qrcode.viewfinder")
    static let monRepas = Module(id: "monRepas", titre: "Mon repas au self", ordre: 215, symbole: "fork.knife")
}

/// Logique d'écran pure (testée hors iOS).
public enum SelfRestauration {
    public static let declaration = DeclarationModule(.selfRestauration) { c in
        c.profil == .personnel && (c.a("repas.scanner") || c.a("repas.gerer"))
    }

    public static let declarationMonRepas = DeclarationModule(.monRepas) { c in c.profil == .personnel }

    public static let cheminListe = "/repas/self/liste-secours"
    public static let cheminGeste = "/repas/self/geste"
    public static let cheminQr = "/repas/qr"
    public static let cheminMonRepas = "/repas/mon-repas"
    public static let validiteGeste: TimeInterval = 48 * 3600

    public static func cheminAnnulationMonRepas(_ id: String) -> String { "\(cheminMonRepas)/\(seg(id))/annuler" }

    /// Les empreintes possibles de ce que la caméra a lu (même calcul que le serveur). `hacher` : SHA-256 en hexadécimal.
    public static func empreintes(_ etablissement: String, _ lu: String, hacher: (String) -> String) -> [String] {
        let brut = lu.trimmingCharacters(in: .whitespacesAndNewlines).lowercased()
        let carte = brut.filter { !$0.isWhitespace && $0 != "-" }
        let formes = brut == carte ? [brut] : [brut, carte]
        return formes.map { "h1:" + hacher("\(etablissement):\($0)") }
    }

    public static func trouver(_ liste: ListeSelf, _ lu: String, hacher: (String) -> String) -> EleveSelf? {
        let e = Set(empreintes(liste.etablissementId, lu, hacher: hacher))
        return liste.eleves.first { el in el.empreintes.contains { e.contains($0) } }
    }

    public static func nom(_ e: EleveSelf?) -> String {
        guard let e else { return "Élève non reconnu" }
        let n = [e.prenom, e.nom?.uppercased()].compactMap { $0 }.joined(separator: " ")
        return n.trimmingCharacters(in: .whitespaces).isEmpty ? "Élève protégé" : n
    }

    /// Élèves de la liste dont le nom contient la saisie ; les protégés ne sont pas cherchables.
    public static func chercher(_ liste: ListeSelf, _ saisie: String) -> [EleveSelf] {
        let s = saisie.trimmingCharacters(in: .whitespaces).lowercased()
        if s.count < 2 { return [] }
        let trouves = liste.eleves.filter { e in
            guard let n = e.nom?.lowercased() else { return false }
            let p = (e.prenom ?? "").lowercased()
            return "\(p) \(n)".contains(s) || "\(n) \(p)".contains(s)
        }
        return Array(trouves.prefix(20))
    }

    /// Verdict local : indication pour servir ; le serveur tranche à l'envoi.
    public static func verdict(_ liste: ListeSelf, _ eleve: EleveSelf?, kind: String, attente: [GesteSelf], hacher: (String) -> String) -> VerdictSelf {
        let suite = liste.servirHorsDroit ? "Servir ; le serveur vérifiera." : "Demander au responsable avant de servir."
        guard let eleve else { return VerdictSelf(vert: false, titre: "Pas dans la liste du jour", message: suite, consignes: []) }
        let consignes = liste.consignes == "disponibles" ? eleve.consignes : ["Consignes : voir la liste de l'infirmerie"]
        let deja = attente.contains { g in
            guard g.kind == kind else { return false }
            if g.eleveId == eleve.eleveId { return true }
            guard let b = g.badge else { return false }
            return empreintes(liste.etablissementId, b, hacher: hacher).contains { eleve.empreintes.contains($0) }
        }
        if deja { return VerdictSelf(vert: false, titre: "Déjà passé sur ce téléphone", message: "Ne pas compter deux fois.", consignes: consignes) }
        switch eleve.droits[kind] {
        case "du": return VerdictSelf(vert: true, titre: "Repas prévu", message: "Servir.", consignes: consignes)
        case "non_du": return VerdictSelf(vert: false, titre: "Pas de repas prévu aujourd'hui", message: suite, consignes: consignes)
        default: return VerdictSelf(vert: false, titre: "Aucun repas à ce service", message: suite, consignes: consignes)
        }
    }

    /// Service proposé selon l'heure : le soir à partir de 16 h.
    public static func serviceParDefaut(_ liste: ListeSelf?, heure: Int) -> String {
        let voulu = heure >= 16 ? "soir" : "midi"
        let kinds = liste?.services.map(\.kind) ?? []
        return kinds.isEmpty || kinds.contains(voulu) ? voulu : kinds[0]
    }

    public static func qrDuJour(_ l: [QrRepas], _ jour: String) -> QrRepas? { l.first { String($0.jour.prefix(10)) == jour } }
}

public extension ApiClient {
    func envoyerGesteSelf(_ g: GesteSelf) async throws -> ResultatGesteSelf {
        let corps = CorpsGesteSelf(badge: g.badge, eleveId: g.eleveId, kind: g.kind, a: g.a)
        return try decoder(try await envoyer("POST", SelfRestauration.cheminGeste, corps: try Self.encodeur.encode(corps), cle: g.id))
    }

    func monRepas(du: String, au: String) async throws -> [MonRepas] {
        try await get("\(SelfRestauration.cheminMonRepas)?du=\(q(du))&au=\(q(au))")
    }

    func reserverMonRepas(activiteId: String, jour: String, cle: String? = nil) async throws {
        _ = try await envoyer("POST", SelfRestauration.cheminMonRepas,
                              corps: try Self.encodeur.encode(ReserverMonRepas(activiteId: activiteId, jour: jour)), cle: cle)
    }

    func annulerMonRepas(_ id: String, cle: String? = nil) async throws {
        _ = try await envoyer("POST", SelfRestauration.cheminAnnulationMonRepas(id), corps: nil, cle: cle)
    }

    /// Envoie les passages gardés, dans l'ordre. Un refus définitif retire le geste ; une issue incertaine arrête l'envoi.
    func envoyerGestesSelf(_ journal: JournalSelf) async throws -> EnvoiGestes {
        var envoyes = 0
        var refuses = 0
        var motif: String?
        var dernier: ResultatGesteSelf?
        for g in journal.enAttente() {
            do {
                dernier = try await envoyerGesteSelf(g)
                envoyes += 1
                journal.retirer(g)
            } catch let e as ErreurApi {
                switch e {
                case .nonAuthentifie, .appliTropAncienne: throw e
                default: break
                }
                if ClesIntention.incertaine(e) { break }
                refuses += 1
                motif = e.localizedDescription
                journal.retirer(g)
            }
        }
        return EnvoiGestes(envoyes: envoyes, refuses: refuses, restants: journal.enAttente().count, motif: motif, dernier: dernier)
    }
}
