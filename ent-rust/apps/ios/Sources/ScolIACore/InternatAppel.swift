import Foundation

// « Internat : appel de nuit » (socle 41, lot I10, personnel), miroir d'`InternatAppel.kt`. Sources :
// `ent-types/src/internat_nuit.rs` ; routes `GET/POST /internat/appels`, `GET /internat/appels/{id}`,
// `POST /internat/appels/{id}/pointages`, `/cloture`, `/validation`. Le serveur juge tout (droits, périmètre, liste figée,
// état de l'appel). Sans réseau, un pointage est gardé sur le téléphone avec l'heure du geste puis envoyé tel quel.
// La correction d'un appel clos (motif obligatoire) se fait sur le web. Un élève protégé n'est jamais nommé.

public struct AppelNuit: Codable, Equatable, Sendable, Identifiable {
    public let id: String
    public let nuit: String
    public let typeAppel: String
    public let perimetre: String?
    /// `ouvert`, `clos` ou `valide`.
    public let etat: String
    public let nbAttendus: Int?
    public let complement: Int?
}

public struct LigneAppelNuit: Codable, Equatable, Sendable, Identifiable {
    public var id: String { eleveId }
    public let eleveId: String
    public let nom: String?
    public let prenom: String?
    public let protege: Bool?
    public let chambreCode: String?
    public let litNumero: Int?
    public let statut: String
    public var marque: String?
    /// Permission particulière de la nuit (INT-258).
    public var permission: String? = nil
    public let conflit: Bool?
    public let renvoiInfirmerie: Bool?
    public init(eleveId: String, nom: String? = nil, prenom: String? = nil, protege: Bool? = false, chambreCode: String? = nil, litNumero: Int? = nil, statut: String = "attendu", marque: String? = nil, conflit: Bool? = false, renvoiInfirmerie: Bool? = false) {
        self.eleveId = eleveId; self.nom = nom; self.prenom = prenom; self.protege = protege; self.chambreCode = chambreCode
        self.litNumero = litNumero; self.statut = statut; self.marque = marque; self.conflit = conflit; self.renvoiInfirmerie = renvoiInfirmerie
    }
}

public struct VueAppelNuit: Codable, Equatable, Sendable {
    public let appel: AppelNuit
    public var lignes: [LigneAppelNuit]
    public var nbPointes: Int?
    public init(appel: AppelNuit, lignes: [LigneAppelNuit], nbPointes: Int? = 0) {
        self.appel = appel; self.lignes = lignes; self.nbPointes = nbPointes
    }
}

public struct OuvertureAppelNuit: Encodable, Equatable, Sendable {
    public let nuit: String?
    public let typeAppel: String
    public let perimetre: String
    public init(nuit: String?, typeAppel: String, perimetre: String = "internat") {
        self.nuit = nuit; self.typeAppel = typeAppel; self.perimetre = perimetre
    }
}

/// Corps d'un pointage ; `a` : heure du geste (ISO 8601).
public struct PointageNuit: Encodable, Equatable, Sendable {
    public let eleveId: String
    public let marque: String
    public let a: String?
    public init(eleveId: String, marque: String, a: String? = nil) { self.eleveId = eleveId; self.marque = marque; self.a = a }
}

public struct ClotureAppelNuit: Decodable, Equatable, Sendable {
    public let appel: AppelNuit
    public let casOuverts: [String]?
}

public struct ValidationAppelNuit: Decodable, Equatable, Sendable {
    public let appel: AppelNuit
    public let urgence: String?
    public let nbEcarts: Int?
    public let casOuverts: Int?
}

public struct PointageEnAttente: Codable, Equatable, Sendable {
    public let appel: String
    public let eleve: String
    public let marque: String
    public let a: String
    public init(appel: String, eleve: String, marque: String, a: String) { self.appel = appel; self.eleve = eleve; self.marque = marque; self.a = a }
}

public struct EnvoiPointages: Equatable, Sendable {
    public let envoyes: Int
    public let refuses: Int
    public let restants: Int
    public let motif: String?
}

/// Pointages non envoyés (logique pure) : un seul geste par élève et par appel, le dernier l'emporte.
public final class JournalAppelNuit: @unchecked Sendable {
    private var liste: [PointageEnAttente] = []
    private let verrou = NSLock()
    public init() {}

    public func noter(_ p: PointageEnAttente) {
        verrou.lock(); defer { verrou.unlock() }
        liste.removeAll { $0.appel == p.appel && $0.eleve == p.eleve }
        liste.append(p)
    }

    public func retirer(_ p: PointageEnAttente) {
        verrou.lock(); defer { verrou.unlock() }
        liste.removeAll { $0 == p }
    }

    public func toutEffacer() {
        verrou.lock(); defer { verrou.unlock() }
        liste = []
    }

    public func enAttente() -> [PointageEnAttente] {
        verrou.lock(); defer { verrou.unlock() }
        return liste
    }

    public func pour(_ appel: String) -> [PointageEnAttente] { enAttente().filter { $0.appel == appel } }

    public func exporter() throws -> Data { try JSONEncoder().encode(enAttente()) }

    public func importer(_ data: Data) throws {
        let l = try JSONDecoder().decode([PointageEnAttente].self, from: data)
        verrou.lock(); defer { verrou.unlock() }
        liste = l
    }
}

public extension Module {
    static let internatAppel = Module(id: "internatAppel", titre: "Internat : appel de nuit", ordre: 213, symbole: "checklist")
}

public extension ApiClient {
    func appelsNuit(_ nuit: String) async throws -> [AppelNuit] { try await get(InternatAppel.cheminNuit(nuit)) }

    func vueAppelNuit(_ id: String) async throws -> VueAppelNuit { try await get(InternatAppel.cheminVue(id)) }

    func ouvrirAppelNuit(_ corps: OuvertureAppelNuit, cle: String? = nil) async throws -> VueAppelNuit {
        try decoder(try await envoyer("POST", InternatAppel.chemin, corps: try Self.encodeur.encode(corps), cle: cle))
    }

    func pointerNuit(_ appel: String, _ corps: PointageNuit, cle: String? = nil) async throws {
        _ = try await envoyer("POST", InternatAppel.cheminPointages(appel), corps: try Self.encodeur.encode(corps), cle: cle)
    }

    func cloturerAppelNuit(_ id: String, cle: String? = nil) async throws -> ClotureAppelNuit {
        try decoder(try await envoyer("POST", InternatAppel.cheminCloture(id), corps: Data("{}".utf8), cle: cle))
    }

    func validerAppelNuit(_ id: String, cle: String? = nil) async throws -> ValidationAppelNuit {
        try decoder(try await envoyer("POST", InternatAppel.cheminValidation(id), corps: Data("{}".utf8), cle: cle))
    }

    /// Envoie les pointages gardés, dans l'ordre. Un refus définitif retire le geste ; une issue incertaine arrête l'envoi.
    func envoyerPointagesNuit(_ journal: JournalAppelNuit, cles: ClesIntention) async throws -> EnvoiPointages {
        var envoyes = 0
        var refuses = 0
        var motif: String?
        for p in journal.enAttente() {
            guard journal.enAttente().contains(p) else { continue }
            do {
                try await cles.executer("internat-pointage:\(p.appel):\(p.eleve):\(p.marque):\(p.a)") { (k: String) async throws -> Void in
                    try await self.pointerNuit(p.appel, PointageNuit(eleveId: p.eleve, marque: p.marque, a: p.a), cle: k)
                }
                envoyes += 1
                journal.retirer(p)
            } catch let e as ErreurApi {
                switch e {
                case .nonAuthentifie, .appliTropAncienne: throw e
                default: break
                }
                if ClesIntention.incertaine(e) { break }
                refuses += 1
                motif = e.localizedDescription
                journal.retirer(p)
            }
        }
        return EnvoiPointages(envoyes: envoyes, refuses: refuses, restants: journal.enAttente().count, motif: motif)
    }
}

/// Logique d'écran pure (testée hors iOS). Aucune règle métier : le serveur décide.
public enum InternatAppel {
    public static let declaration = DeclarationModule(.internatAppel) { c in c.profil == .personnel && c.a("internat.appel") }

    public static let chemin = "/internat/appels"

    public static let types: [(code: String, libelle: String)] = [
        ("soir", "Appel du soir"), ("matin", "Appel du matin"), ("extinction", "Extinction des feux"), ("ronde", "Ronde"),
    ]

    public static let marques: [(code: String, libelle: String)] = [
        ("present", "Présent"), ("absent", "Absent"), ("activite", "En activité"), ("infirmerie", "À l'infirmerie"), ("parti", "Parti"),
    ]

    public static let aucunAppel = "Aucun appel n'est ouvert pour cette nuit."
    public static let mentionWeb = "La correction d'un appel clos, les cas et la procédure se traitent sur le web."

    public static func cheminNuit(_ nuit: String) -> String { "\(chemin)?nuit=\(q(nuit))" }
    public static func cheminVue(_ id: String) -> String { "\(chemin)/\(seg(id))" }
    public static func cheminPointages(_ id: String) -> String { "\(cheminVue(id))/pointages" }
    public static func cheminCloture(_ id: String) -> String { "\(cheminVue(id))/cloture" }
    public static func cheminValidation(_ id: String) -> String { "\(cheminVue(id))/validation" }

    /// La nuit court de midi à midi.
    public static func nuitEnCours(_ maintenant: Date, calendrier: Calendar = .current) -> String {
        let c = calendrier.dateComponents([.year, .month, .day], from: maintenant.addingTimeInterval(-12 * 3600))
        return String(format: "%04d-%02d-%02d", c.year ?? 0, c.month ?? 0, c.day ?? 0)
    }

    public static func libelleType(_ code: String) -> String {
        if let t = types.first(where: { $0.code == code }) { return t.libelle }
        switch code {
        case "arrivee": return "Appel d'arrivée"
        case "etude": return "Appel d'étude"
        case "rassemblement": return "Rassemblement"
        default: return "Appel"
        }
    }

    public static func libelleEtat(_ code: String) -> String {
        switch code {
        case "ouvert": return "Ouvert"
        case "clos": return "Clos, à valider"
        case "valide": return "Validé"
        default: return code
        }
    }

    public static func marquesPossibles(_ statut: String) -> [(code: String, libelle: String)] {
        statut == "retire" || statut == "non_attendu" ? [("non_attendu_present", "Présent, non attendu")] : marques
    }

    public static func libelleMarque(_ code: String?) -> String {
        switch code {
        case nil: return "Pas encore pointé"
        case "non_attendu_present": return "Présent, non attendu"
        case "vu": return "Vu"
        case "retard": return "En retard"
        case .some(let c): return marques.first { $0.code == c }?.libelle ?? c
        }
    }

    public static func nom(_ l: LigneAppelNuit) -> String {
        if l.protege == true { return "Élève protégé" }
        let n = [l.prenom, l.nom].compactMap { $0 }.joined(separator: " ")
        return n.trimmingCharacters(in: .whitespaces).isEmpty ? "Élève" : n
    }

    public static func lieu(_ l: LigneAppelNuit) -> String {
        guard let c = l.chambreCode, !c.isEmpty else { return "Sans chambre" }
        return "Chambre \(c)" + (l.litNumero.map { " · lit \($0)" } ?? "")
    }

    /// Par chambre puis lit puis nom.
    public static func ordonner(_ l: [LigneAppelNuit]) -> [LigneAppelNuit] {
        l.sorted { a, b in
            let ca = a.chambreCode ?? "~", cb = b.chambreCode ?? "~"
            if ca != cb { return ca < cb }
            let la = a.litNumero ?? Int.max, lb = b.litNumero ?? Int.max
            if la != lb { return la < lb }
            if nom(a) != nom(b) { return nom(a) < nom(b) }
            return a.eleveId < b.eleveId
        }
    }

    /// La vue avec les pointages gardés sur le téléphone posés par-dessus.
    public static func appliquer(_ v: VueAppelNuit, _ attente: [PointageEnAttente]) -> VueAppelNuit {
        var parEleve: [String: String] = [:]
        for p in attente where p.appel == v.appel.id { parEleve[p.eleve] = p.marque }
        if parEleve.isEmpty { return v }
        var r = v
        r.lignes = v.lignes.map { l in
            var n = l
            if let m = parEleve[l.eleveId] { n.marque = m }
            return n
        }
        r.nbPointes = r.lignes.filter { $0.marque != nil }.count
        return r
    }

    public static func resume(_ v: VueAppelNuit) -> String { "\(v.lignes.filter { $0.marque != nil }.count) / \(v.lignes.count) pointés" }

    public static func messageCloture(_ cas: Int) -> String { cas == 0 ? "Appel clos." : "Appel clos : \(cas) cas ouvert(s) à traiter." }

    public static func messageValidation(_ r: ValidationAppelNuit) -> String {
        let n = r.nbEcarts ?? 0
        return n == 0 ? "Appel validé : aucun écart." : "Appel validé (\(r.urgence ?? "U3")) : \(n) écart(s), \(r.casOuverts ?? 0) cas ouvert(s)."
    }
}
