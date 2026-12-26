import Foundation

// MARK: Mes rendez-vous (socle 19, AG4). Miroir de `MesRendezVous.kt`.
// Le serveur décide des droits, des délais et de ce que chacun voit ; lecture directe, rien gardé sur le téléphone.

public struct PropositionRdv: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let debut: String
    public let fin: String
}

public struct RdvIndividuel: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let eleveNom: String?
    public let nature: String
    public let restreint: Bool
    public let hoteNom: String?
    public let statut: String
    public let motifCategorie: String
    public let modalite: String
    public let salleLibelle: String?
    public let lieuTexte: String?
    public let debut: String?
    public let obligatoire: Bool
    public let propositions: [PropositionRdv]
    public let jeSuisHote: Bool
    public let informeSeulement: Bool
    public let motifDernierFait: String?
}

public struct HoteRdv: Decodable, Equatable, Identifiable, Sendable {
    public let userId: String
    public let nom: String?
    public let role: String
    public var id: String { userId }
}

public struct CreneauPropose: Encodable, Equatable, Hashable, Sendable {
    public let debut: String
    public let fin: String
    public init(debut: String, fin: String) { self.debut = debut; self.fin = fin }
}

public struct CreneauxRdv: Encodable, Equatable, Hashable, Sendable {
    public let creneaux: [CreneauPropose]
}

public struct DemandeRdv: Encodable, Equatable, Hashable, Sendable {
    public let eleveId: String
    public let hoteUserId: String
    public let motifCategorie: String
    public let motifDetail: String?
    public let modalite: String
    public let accessibilite: Bool
    public let interprete: Bool
}

/// Un créneau saisi : jour `jj/mm/aaaa`, heures `hh:mm` (heure de Paris).
public struct SaisieCreneauRdv: Equatable, Sendable {
    public var jour = ""
    public var debut = ""
    public var fin = ""
    public init(jour: String = "", debut: String = "", fin: String = "") { self.jour = jour; self.debut = debut; self.fin = fin }
    public var vide: Bool { [jour, debut, fin].allSatisfy { $0.trimmingCharacters(in: .whitespaces).isEmpty } }
}

/// Boutons proposés sur un rendez-vous (affichage seulement ; le serveur reste juge).
public enum ActionRdv: String, Sendable { case choisir, proposer, marquer, empechement, refuser, annuler }

public extension Module {
    static let mesRendezVous = Module(id: "mes_rdv", titre: "Mes rendez-vous", ordre: 86, symbole: "calendar.badge.clock")
}

public enum MesRendezVous {
    /// Tous les profils : chacun ne reçoit que ses rendez-vous.
    public static let declaration = DeclarationModule(.mesRendezVous) { _ in true }

    public static let motifs = ["resultats", "comportement", "assiduite", "orientation", "organisation", "sante_logistique", "autre"]
    public static let modalites = ["presentiel", "visio", "telephone"]
    public static let creneauxMax = 3

    public static func libelleStatut(_ s: String) -> String {
        switch s {
        case "demande": return "Demande envoyée"
        case "propose": return "Créneaux proposés"
        case "confirme": return "Confirmé"
        case "honore": return "Tenu"
        case "non_venu": return "Non venu"
        case "annule": return "Annulé"
        case "refuse": return "Refusé"
        case "a_revoir": return "À revoir"
        default: return "—"
        }
    }

    public static func libelleNature(_ n: String) -> String {
        switch n {
        case "scolaire": return "Rendez-vous scolaire"
        case "vie_scolaire": return "Vie scolaire"
        case "direction": return "Direction"
        case "orientation": return "Orientation"
        case "convocation": return "Convocation"
        case "psychologue": return "Psychologue"
        case "infirmerie": return "Infirmerie"
        case "social": return "Service social"
        case "disciplinaire": return "Entretien disciplinaire"
        case "protection": return "Protection de l'enfance"
        default: return "Rendez-vous"
        }
    }

    public static func libelleMotif(_ m: String) -> String {
        switch m {
        case "resultats": return "Résultats"
        case "comportement": return "Comportement"
        case "assiduite": return "Assiduité"
        case "orientation": return "Orientation"
        case "organisation": return "Organisation"
        case "sante_logistique": return "Santé (logistique)"
        default: return "Autre motif"
        }
    }

    public static func libelleModalite(_ m: String) -> String {
        switch m {
        case "presentiel": return "En présentiel"
        case "visio": return "En visio"
        case "telephone": return "Par téléphone"
        default: return "Modalité à préciser"
        }
    }

    public static func libelleRoleHote(_ r: String) -> String {
        switch r {
        case "prof": return "professeur"
        case "cpe": return "vie scolaire"
        case "direction": return "direction"
        case "administratif": return "secrétariat"
        case "infirmerie": return "infirmerie"
        default: return "établissement"
        }
    }

    public static func libelleHote(_ h: HoteRdv) -> String {
        "\(h.nom ?? "") (\(libelleRoleHote(h.role)))".trimmingCharacters(in: .whitespaces)
    }

    private static let paris = TimeZone(identifier: "Europe/Paris")!

    private static func instant(_ iso: String) -> Date? {
        let sans = iso.replacingOccurrences(of: #"\.\d+"#, with: "", options: .regularExpression)
        return ISO8601DateFormatter().date(from: sans)
    }

    /// Date et heure à Paris ; la chaîne reçue si elle est illisible.
    public static func moment(_ iso: String) -> String {
        guard let d = instant(iso) else { return iso }
        let f = DateFormatter()
        f.locale = Locale(identifier: "fr_FR")
        f.timeZone = paris
        f.dateFormat = "EEEE d MMMM yyyy 'à' HH'h'mm"
        return f.string(from: d)
    }

    /// Vide pour une personne simplement informée (R-AG12).
    public static func horaire(_ r: RdvIndividuel) -> String {
        r.informeSeulement ? "" : r.debut.map(moment) ?? ""
    }

    public static func titre(_ r: RdvIndividuel) -> String {
        [libelleNature(r.nature), r.eleveNom ?? ""].filter { !$0.isEmpty }.joined(separator: " · ")
    }

    public static func detail(_ r: RdvIndividuel) -> String {
        [r.hoteNom.map { "Avec \($0)" }, libelleMotif(r.motifCategorie), libelleModalite(r.modalite), r.salleLibelle ?? r.lieuTexte]
            .compactMap { $0 }.joined(separator: " · ")
    }

    public static func attendMonChoix(_ r: RdvIndividuel) -> Bool {
        r.statut == "propose" && !r.jeSuisHote && !r.informeSeulement && !r.propositions.isEmpty
    }

    public static func attendMesCreneaux(_ r: RdvIndividuel) -> Bool {
        r.jeSuisHote && (r.statut == "demande" || r.statut == "a_revoir")
    }

    public static func actions(_ r: RdvIndividuel) -> Set<ActionRdv> {
        if r.informeSeulement || ["annule", "refuse", "honore", "non_venu"].contains(r.statut) { return [] }
        let confirme = r.statut == "confirme"
        var a: Set<ActionRdv> = []
        if attendMonChoix(r) { a.insert(.choisir) }
        if attendMesCreneaux(r) { a.insert(.proposer) }
        if confirme && r.jeSuisHote { a.insert(.marquer) }
        if confirme && !r.jeSuisHote { a.insert(.empechement) }
        // Le serveur ne « refuse » qu'une demande reçue ; tout le reste s'annule.
        a.insert(r.jeSuisHote && r.statut == "demande" ? .refuser : .annuler)
        return a
    }

    /// Ceux qui attendent une action d'abord, puis confirmés, en attente, clos ; par date dans chaque groupe.
    public static func trier(_ l: [RdvIndividuel]) -> [RdvIndividuel] {
        func rang(_ r: RdvIndividuel) -> Int {
            if attendMonChoix(r) || attendMesCreneaux(r) { return 0 }
            if r.statut == "confirme" { return 1 }
            return ["demande", "propose", "a_revoir"].contains(r.statut) ? 2 : 3
        }
        func cle(_ i: Int) -> (Int, Date, Int) { (rang(l[i]), l[i].debut.flatMap(instant) ?? .distantPast, i) }
        return l.indices.sorted { cle($0) < cle($1) }.map { l[$0] }
    }

    /// Message si le motif manque ou est trop long, sinon `nil`.
    public static func erreurMotif(_ r: RdvIndividuel, _ action: ActionRdv, _ motif: String) -> String? {
        let obligatoire = action == .refuser || action == .empechement || (action == .annuler && r.jeSuisHote)
        let net = motif.trimmingCharacters(in: .whitespacesAndNewlines)
        if obligatoire && net.isEmpty { return "Indiquez le motif." }
        return net.count > 300 ? "Motif : 300 caractères au plus." : nil
    }

    private static func heure(_ s: String) -> (Int, Int)? {
        let p = s.trimmingCharacters(in: .whitespaces).split(whereSeparator: { ":hH".contains($0) })
        guard p.count == 2, p[0].count <= 2, p[1].count == 2, let h = Int(p[0]), let m = Int(p[1]),
              (0..<24).contains(h), (0..<60).contains(m) else { return nil }
        return (h, m)
    }

    private enum Compose { case creneau(CreneauPropose), erreur(String) }

    private static func composer(_ s: SaisieCreneauRdv) -> Compose {
        guard let jour = Formulaires.dateIso(s.jour) else { return .erreur("Indiquez le jour (jj/mm/aaaa).") }
        guard let d = heure(s.debut) else { return .erreur("Heure de début invalide.") }
        guard let f = heure(s.fin) else { return .erreur("Heure de fin invalide.") }
        if f <= d { return .erreur("La fin doit être après le début.") }
        let j = jour.split(separator: "-").compactMap { Int($0) }
        var cal = Calendar(identifier: .gregorian)
        cal.timeZone = paris
        func utc(_ t: (Int, Int)) -> String? {
            cal.date(from: DateComponents(year: j[0], month: j[1], day: j[2], hour: t.0, minute: t.1))
                .map { ISO8601DateFormatter().string(from: $0) }
        }
        guard j.count == 3, let debut = utc(d), let fin = utc(f) else { return .erreur("Date invalide.") }
        return .creneau(CreneauPropose(debut: debut, fin: fin))
    }

    private static func valider(_ lignes: [SaisieCreneauRdv]) -> (CreneauxRdv?, String?) {
        let remplies = lignes.filter { !$0.vide }
        if remplies.isEmpty { return (nil, "Proposez au moins un créneau.") }
        if remplies.count > creneauxMax { return (nil, "Trois créneaux au plus.") }
        var v: [CreneauPropose] = []
        for l in remplies {
            switch composer(l) {
            case .erreur(let m): return (nil, m)
            case .creneau(let c): v.append(c)
            }
        }
        if Set(v.map(\.debut)).count != v.count { return (nil, "Deux créneaux commencent à la même heure.") }
        return (CreneauxRdv(creneaux: v), nil)
    }

    /// Message de saisie, ou `nil` (les lignes entièrement vides sont ignorées).
    public static func erreurCreneaux(_ lignes: [SaisieCreneauRdv]) -> String? { valider(lignes).1 }

    public static func creneaux(_ lignes: [SaisieCreneauRdv]) -> CreneauxRdv? { valider(lignes).0 }

    public static func demande(eleveId: String, hoteUserId: String?, motif: String, detail: String, modalite: String,
                               accessibilite: Bool, interprete: Bool) -> DemandeRdv? {
        let net = detail.trimmingCharacters(in: .whitespacesAndNewlines)
        return hoteUserId.map {
            DemandeRdv(eleveId: eleveId, hoteUserId: $0, motifCategorie: motif, motifDetail: net.isEmpty ? nil : net,
                       modalite: modalite, accessibilite: accessibilite, interprete: interprete)
        }
    }
}

public extension ApiClient {
    func mesRendezVous() async throws -> [RdvIndividuel] { try await get("/agenda/rdv") }

    func hotesRdv(_ eleveId: String) async throws -> [HoteRdv] { try await get("/agenda/rdv/hotes?eleve_id=\(q(eleveId))") }

    func demanderRdv(_ corps: DemandeRdv, cle: String? = nil) async throws {
        _ = try await envoyer("POST", "/agenda/rdv/demandes", corps: try Self.encodeur.encode(corps), cle: cle)
    }

    private func gesteRdv<C: Encodable>(_ id: String, _ geste: String, _ corps: C, _ cle: String?) async throws {
        _ = try await envoyer("POST", "/agenda/rdv/\(seg(id))/\(geste)", corps: try Self.encodeur.encode(corps), cle: cle)
    }

    func choisirCreneauRdv(_ id: String, propositionId: String, cle: String? = nil) async throws {
        try await gesteRdv(id, "choisir", ["proposition_id": propositionId], cle)
    }

    func refuserRdv(_ id: String, motif: String, cle: String? = nil) async throws {
        try await gesteRdv(id, "refuser", ["motif": motif.trimmingCharacters(in: .whitespacesAndNewlines)], cle)
    }

    func annulerRdv(_ id: String, motif: String, cle: String? = nil) async throws {
        try await gesteRdv(id, "annuler", ["motif": motif.trimmingCharacters(in: .whitespacesAndNewlines)], cle)
    }

    func empechementRdv(_ id: String, motif: String, cle: String? = nil) async throws {
        try await gesteRdv(id, "empechement", ["motif": motif.trimmingCharacters(in: .whitespacesAndNewlines)], cle)
    }

    /// `issue` : `honore` ou `non_venu`.
    func marquerRdv(_ id: String, issue: String, cle: String? = nil) async throws {
        try await gesteRdv(id, "marquer", ["issue": issue], cle)
    }

    func proposerCreneauxRdv(_ id: String, _ corps: CreneauxRdv, cle: String? = nil) async throws {
        try await gesteRdv(id, "creneaux", corps, cle)
    }
}
