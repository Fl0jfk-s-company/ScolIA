import Foundation

// MARK: - Périscolaire et transports (socle 43, lots P0 et T0) : miroir de `Periscolaire.kt`
// Source : `ent-types/src/periscolaire.rs`. Le serveur décide de tout (places, liste d'attente, droits, cloisonnement) ;
// l'appli ne fait que le quotidien : l'appel d'une séance d'activité et « qui monte à quel arrêt ». Créer une
// activité, inscrire, abonner et importer restent sur le web (D-003).

public struct ActivitePeriscolaire: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let code: String
    public let libelle: String
    public let nature: String
    public let places: Int?
    public let inscrits: Int
    public let enAttente: Int
    /// Jours ISO : 1 = lundi … 7 = dimanche.
    public let jours: [Int]
    /// `HH:MM:SS`.
    public let heureDebut: String
    public let heureFin: String
    public let du: String
    public let au: String
    /// `brouillon`, `ouverte`, `close`, `annulee`.
    public let etat: String
    public init(id: String, code: String = "c", libelle: String, nature: String = "club", places: Int? = nil, inscrits: Int = 0,
                enAttente: Int = 0, jours: [Int] = [], heureDebut: String = "17:00:00", heureFin: String = "18:00:00",
                du: String = "2026-09-01", au: String = "2027-06-01", etat: String = "ouverte") {
        self.id = id; self.code = code; self.libelle = libelle; self.nature = nature; self.places = places
        self.inscrits = inscrits; self.enAttente = enAttente; self.jours = jours; self.heureDebut = heureDebut
        self.heureFin = heureFin; self.du = du; self.au = au; self.etat = etat
    }
}

public struct SeanceActivite: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let activiteId: String
    public let jour: String
    /// `prevue`, `tenue`, `annulee`.
    public let etat: String
    public let annulationMotif: String?
    public init(id: String, activiteId: String, jour: String, etat: String, annulationMotif: String? = nil) {
        self.id = id; self.activiteId = activiteId; self.jour = jour; self.etat = etat; self.annulationMotif = annulationMotif
    }
}

public struct InscriptionActivite: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let eleveId: String
    /// `inscrit`, `attente`, `attente_autorisation`.
    public let etat: String
    public let eleveLibelle: String
    /// Absence ou départ annoncé par la famille (l'élève reste attendu).
    public let annonce: String?
    public init(id: String, eleveId: String, etat: String, eleveLibelle: String = "", annonce: String? = nil) {
        self.id = id; self.eleveId = eleveId; self.etat = etat; self.eleveLibelle = eleveLibelle; self.annonce = annonce
    }
}

public struct PresenceActivite: Decodable, Equatable, Sendable {
    public let eleveId: String
    /// `present`, `absent`, `excuse`.
    public let statut: String
    public let eleveLibelle: String
    public init(eleveId: String, statut: String, eleveLibelle: String = "") {
        self.eleveId = eleveId; self.statut = statut; self.eleveLibelle = eleveLibelle
    }
}

public struct AppelActivite: Decodable, Equatable, Sendable {
    public let seance: SeanceActivite
    public let presences: [PresenceActivite]
    public init(seance: SeanceActivite, presences: [PresenceActivite] = []) { self.seance = seance; self.presences = presences }
}

/// Corps de `POST /periscolaire/seances/{id}/appel`.
public struct LigneAppelActivite: Encodable, Equatable, Sendable {
    public let eleveId: String
    public let statut: String
    public init(eleveId: String, statut: String) { self.eleveId = eleveId; self.statut = statut }
}

public struct AppelActiviteBody: Encodable, Equatable, Sendable {
    public let presences: [LigneAppelActivite]
    public init(presences: [LigneAppelActivite]) { self.presences = presences }
}

public struct ArretTransport: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let ordre: Int
    public let libelle: String
    public let heureMatin: String?
    public let heureSoir: String?
    public init(id: String, ordre: Int, libelle: String, heureMatin: String? = nil, heureSoir: String? = nil) {
        self.id = id; self.ordre = ordre; self.libelle = libelle; self.heureMatin = heureMatin; self.heureSoir = heureSoir
    }
}

public struct LigneTransport: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let code: String
    public let libelle: String
    public let organisateur: String
    public let arrets: [ArretTransport]
    public let abonnes: Int
    public init(id: String, code: String = "l", libelle: String, organisateur: String = "region", arrets: [ArretTransport] = [], abonnes: Int = 0) {
        self.id = id; self.code = code; self.libelle = libelle; self.organisateur = organisateur; self.arrets = arrets; self.abonnes = abonnes
    }
}

public struct MonteeTransport: Decodable, Equatable, Identifiable, Sendable {
    public var id: String { abonnementId }
    public let eleveId: String
    public let abonnementId: String
    public let arretMonteeId: String
    public let arretDescenteId: String
    public let eleveLibelle: String
    public init(eleveId: String, abonnementId: String, arretMonteeId: String, arretDescenteId: String, eleveLibelle: String = "") {
        self.eleveId = eleveId; self.abonnementId = abonnementId; self.arretMonteeId = arretMonteeId
        self.arretDescenteId = arretDescenteId; self.eleveLibelle = eleveLibelle
    }
}

public extension ApiClient {
    func activitesPeriscolaires() async throws -> [ActivitePeriscolaire] { try await get("/periscolaire/activites") }

    func seancesActivite(_ activiteId: String) async throws -> [SeanceActivite] {
        try await get("/periscolaire/activites/\(seg(activiteId))/seances")
    }

    func inscriptionsActivite(_ activiteId: String) async throws -> [InscriptionActivite] {
        try await get("/periscolaire/activites/\(seg(activiteId))/inscriptions")
    }

    /// La liste proposée à l'appel (grille du jour et présences exceptionnelles) : le serveur la compose.
    func attendusSeance(_ seanceId: String) async throws -> [InscriptionActivite] {
        try await get("/periscolaire/seances/\(seg(seanceId))/attendus")
    }

    func appelActivite(_ seanceId: String) async throws -> AppelActivite {
        try await get("/periscolaire/seances/\(seg(seanceId))/appel")
    }

    /// L'appel est rejouable (correction) : la clé d'idempotence évite seulement le doublon d'un envoi coupé.
    func faireAppelActivite(_ seanceId: String, _ corps: AppelActiviteBody, cle: String? = nil) async throws -> AppelActivite {
        try decoder(try await envoyer("POST", "/periscolaire/seances/\(seg(seanceId))/appel", corps: try Self.encodeur.encode(corps), cle: cle))
    }

    func lignesTransport() async throws -> [LigneTransport] { try await get("/transports/lignes") }

    func monteesTransport(_ ligneId: String, jour: String, arretId: String? = nil) async throws -> [MonteeTransport] {
        try await get("/transports/lignes/\(seg(ligneId))/montees?jour=\(q(jour))" + (arretId.map { "&arret_id=\(q($0))" } ?? ""))
    }
}

/// Les élèves qui montent à un arrêt.
public struct GroupeArret: Equatable, Identifiable, Sendable {
    public var id: String { arret.id }
    public let arret: ArretTransport
    public let eleves: [MonteeTransport]
}

/// Logique d'écran pure, testée hors iOS. Aucune règle métier : le serveur valide l'appel (inscrits, séance).
public enum Periscolaire {
    public static let present = "present"
    public static let absent = "absent"
    public static let excuse = "excuse"
    public static let statuts = [present, absent, excuse]

    /// Séances qu'on peut appeler : passées ou du jour, non annulées, la plus récente d'abord, 14 au plus.
    public static func seancesAAppeler(_ seances: [SeanceActivite], aujourdhui: String) -> [SeanceActivite] {
        Array(seances.filter { $0.etat != "annulee" && $0.jour <= aujourdhui }.sorted { $0.jour > $1.jour }.prefix(14))
    }

    public static func libelleStatut(_ s: String) -> String {
        switch s {
        case present: return "Présent"
        case absent: return "Absent"
        case excuse: return "Excusé"
        default: return "?"
        }
    }

    public static func libelleEtatSeance(_ s: SeanceActivite) -> String {
        switch s.etat {
        case "tenue": return "Appel fait"
        case "annulee": return "Annulée"
        default: return "À appeler"
        }
    }

    /// Statuts de départ : ceux de l'appel déjà fait, sinon tout le monde présent (le professeur décoche les absents).
    public static func statutsInitiaux(inscrits: [InscriptionActivite], appel: AppelActivite) -> [String: String] {
        var deja: [String: String] = [:]
        for p in appel.presences { deja[p.eleveId] = p.statut }
        var r: [String: String] = [:]
        for i in inscrits where i.etat == "inscrit" { r[i.eleveId] = deja[i.eleveId] ?? present }
        return r
    }

    /// Les inscrits, dans l'ordre alphabétique des libellés.
    public static func inscritsAppeles(_ inscrits: [InscriptionActivite]) -> [InscriptionActivite] {
        inscrits.filter { $0.etat == "inscrit" }.sorted { $0.eleveLibelle.lowercased() < $1.eleveLibelle.lowercased() }
    }

    public static func corpsAppel(_ statuts: [String: String]) -> AppelActiviteBody {
        AppelActiviteBody(presences: statuts.sorted { $0.key < $1.key }.map { LigneAppelActivite(eleveId: $0.key, statut: $0.value) })
    }

    /// Même appel, même intention : un envoi rejoué après une coupure reprend la clé d'idempotence.
    public static func intention(seanceId: String, _ corps: AppelActiviteBody) -> String {
        "appel-activite:\(seanceId):" + corps.presences.map { "\($0.eleveId)=\($0.statut)" }.joined(separator: ",")
    }

    public static func resume(_ statuts: [String: String]) -> String {
        let p = statuts.values.filter { $0 == present }.count
        let a = statuts.values.filter { $0 == absent }.count
        let e = statuts.values.filter { $0 == excuse }.count
        return "\(p) présent\(p > 1 ? "s" : ""), \(a) absent\(a > 1 ? "s" : ""), \(e) excusé\(e > 1 ? "s" : "")"
    }

    private static let nomsJours = ["lundi", "mardi", "mercredi", "jeudi", "vendredi", "samedi", "dimanche"]

    public static func libelleJours(_ jours: [Int]) -> String {
        let s = Set(jours).sorted().compactMap { (1...7).contains($0) ? nomsJours[$0 - 1] : nil }.joined(separator: ", ")
        return s.prefix(1).uppercased() + s.dropFirst()
    }

    public static func heureCourte(_ h: String?) -> String { h.map { String($0.prefix(5)) } ?? "" }

    public static func phraseHoraire(_ a: ActivitePeriscolaire) -> String {
        "\(libelleJours(a.jours)), de \(heureCourte(a.heureDebut)) à \(heureCourte(a.heureFin))"
    }

    public static func phraseEffectif(_ a: ActivitePeriscolaire) -> String {
        let base = a.places.map { "\(a.inscrits) sur \($0)" } ?? "\(a.inscrits) inscrit\(a.inscrits > 1 ? "s" : "")"
        return a.enAttente > 0 ? "\(base) (\(a.enAttente) en attente)" : base
    }

    /// Activités sur lesquelles un appel a un sens : inscriptions ouvertes ou closes (pas brouillon ni annulée).
    public static func activitesAppelables(_ l: [ActivitePeriscolaire]) -> [ActivitePeriscolaire] {
        l.filter { $0.etat == "ouverte" || $0.etat == "close" }.sorted { $0.libelle.lowercased() < $1.libelle.lowercased() }
    }

    /// « Mairie → Collège » depuis les identifiants d'arrêts de la ligne.
    public static func trajet(_ m: MonteeTransport, ligne: LigneTransport) -> String {
        func nom(_ id: String) -> String { ligne.arrets.first { $0.id == id }?.libelle ?? "?" }
        return "\(nom(m.arretMonteeId)) → \(nom(m.arretDescenteId))"
    }

    /// Élèves qui montent, regroupés par arrêt de montée dans l'ordre du trajet.
    public static func parArret(_ montees: [MonteeTransport], ligne: LigneTransport) -> [GroupeArret] {
        ligne.arrets.sorted { $0.ordre < $1.ordre }.compactMap { a in
            let l = montees.filter { $0.arretMonteeId == a.id }.sorted { $0.eleveLibelle.lowercased() < $1.eleveLibelle.lowercased() }
            return l.isEmpty ? nil : GroupeArret(arret: a, eleves: l)
        }
    }
}

// MARK: - Famille (lot P1) : `GET /famille/periscolaire/activites` et `/calendrier`

public struct ActiviteFamille: Decodable, Equatable, Identifiable, Sendable {
    public let eleveId: String
    public let eleveLibelle: String
    public let activite: ActivitePeriscolaire
    public let inscriptionId: String?
    /// `inscrit`, `attente`, `attente_autorisation` ; nil = pas inscrit.
    public let inscriptionEtat: String?
    public var id: String { activite.id + ":" + eleveId }
    public init(eleveId: String, eleveLibelle: String = "", activite: ActivitePeriscolaire, inscriptionId: String? = nil, inscriptionEtat: String? = nil) {
        self.eleveId = eleveId; self.eleveLibelle = eleveLibelle; self.activite = activite
        self.inscriptionId = inscriptionId; self.inscriptionEtat = inscriptionEtat
    }
}

public struct SeanceFamille: Decodable, Equatable, Identifiable, Sendable {
    public let eleveId: String
    public let eleveLibelle: String
    public let activiteLibelle: String
    public let jour: String
    public let heureDebut: String
    public let heureFin: String
    /// `prevue` ou `annulee`.
    public let etat: String
    public let seanceId: String?
    public let absentAnnonce: Bool?
    /// Départ anticipé annoncé (`HH:MM:SS`).
    public let departAnnonce: String?
    public var id: String { jour + ":" + eleveId + ":" + activiteLibelle }
    public init(eleveId: String, eleveLibelle: String = "", activiteLibelle: String, jour: String, heureDebut: String, heureFin: String, etat: String = "prevue", seanceId: String? = nil, absentAnnonce: Bool? = nil, departAnnonce: String? = nil) {
        self.eleveId = eleveId; self.eleveLibelle = eleveLibelle; self.activiteLibelle = activiteLibelle
        self.jour = jour; self.heureDebut = heureDebut; self.heureFin = heureFin; self.etat = etat
        self.seanceId = seanceId; self.absentAnnonce = absentAnnonce; self.departAnnonce = departAnnonce
    }
}

/// Un avis de car du jour, visible de toutes les familles.
public struct EtatTransport: Decodable, Hashable, Sendable {
    public let ligneLibelle: String
    public let nature: String
    public let retardMinutes: Int?
    public var libelle: String {
        switch nature {
        case "annulee": return "annulée"
        case "retard": return "retard d'environ \(retardMinutes ?? 0) min"
        case "greve": return "perturbée par une grève"
        case "intemperies": return "perturbée par les intempéries"
        case "deviation": return "déviée"
        default: return "perturbation"
        }
    }
}

public extension ApiClient {
    func etatTransports() async throws -> [EtatTransport] { try await get("/famille/transports/jour") }

    func activitesFamille() async throws -> [ActiviteFamille] { try await get("/famille/periscolaire/activites") }

    func calendrierPeriscolaire() async throws -> [SeanceFamille] { try await get("/famille/periscolaire/calendrier") }

    func annoncerAbsencePeriscolaire(_ seanceId: String, eleveId: String, absent: Bool, cle: String? = nil) async throws {
        struct Corps: Encodable { let eleveId: String; let absent: Bool }
        _ = try await envoyer("POST", "/famille/periscolaire/seances/\(seg(seanceId))/absence", corps: try Self.encodeur.encode(Corps(eleveId: eleveId, absent: absent)), cle: cle)
    }

    func annoncerDepartPeriscolaire(_ seanceId: String, eleveId: String, heure: String?, avec: String?, retirer: Bool, cle: String? = nil) async throws {
        struct Corps: Encodable { let eleveId: String; let heure: String?; let avec: String?; let retirer: Bool }
        _ = try await envoyer("POST", "/famille/periscolaire/seances/\(seg(seanceId))/depart", corps: try Self.encodeur.encode(Corps(eleveId: eleveId, heure: heure, avec: avec, retirer: retirer)), cle: cle)
    }

    func demanderInscription(_ activiteId: String, eleveId: String, cle: String? = nil) async throws -> InscriptionActivite {
        try await post("/famille/periscolaire/activites/\(seg(activiteId))/inscription", ["eleve_id": eleveId], cle: cle)
    }

    /// La famille prend la place proposée (43 PS7) ; le serveur refuse si le délai est passé.
    func accepterPlaceFamille(_ inscriptionId: String, cle: String? = nil) async throws {
        _ = try await envoyer("POST", "/famille/periscolaire/inscriptions/\(seg(inscriptionId))/accepter", corps: Data("{}".utf8), cle: cle)
    }

    func retirerInscriptionFamille(_ inscriptionId: String, cle: String? = nil) async throws -> InscriptionActivite {
        try await post("/famille/periscolaire/inscriptions/\(seg(inscriptionId))/retrait", [:], cle: cle)
    }
}

public enum PeriscolaireFamille {
    public static func inscrit(_ a: ActiviteFamille) -> Bool {
        ["inscrit", "attente", "attente_autorisation", "proposee"].contains(a.inscriptionEtat ?? "")
    }

    public static func libelleEtat(_ etat: String?) -> String {
        switch etat {
        case "inscrit": return "Inscrit"
        case "attente": return "Liste d'attente"
        case "proposee": return "Une place vous est proposée"
        case "attente_autorisation": return "En attente d'autorisation"
        default: return "Non inscrit"
        }
    }

    public static func intentionInscription(activiteId: String, eleveId: String) -> String { "per-inscr:\(activiteId):\(eleveId)" }

    public static func libelleSeance(_ s: SeanceFamille) -> String {
        "\(s.eleveLibelle) · \(s.activiteLibelle) · \(s.heureDebut.prefix(5))–\(s.heureFin.prefix(5))" + (s.etat == "annulee" ? " · ANNULÉE" : "")
    }
}

// MARK: - Remise en fin d'activité (P2)

public struct PersonneHabilitee: Decodable, Equatable, Identifiable, Sendable {
    public let personneId: String
    public let nom: String
    public let prenom: String?
    public let relation: String
    public var id: String { personneId }
    public init(personneId: String, nom: String, prenom: String? = nil, relation: String) {
        self.personneId = personneId; self.nom = nom; self.prenom = prenom; self.relation = relation
    }
}

public struct RemisePeriscolaire: Decodable, Equatable, Sendable {
    public let id: String
    public let personneId: String
    public let relation: String
}

public extension ApiClient {
    func personnesHabilitees(_ seanceId: String, eleveId: String) async throws -> [PersonneHabilitee] {
        try await get("/periscolaire/seances/\(seg(seanceId))/remise/\(seg(eleveId))")
    }

    func remettreEleve(_ seanceId: String, eleveId: String, personneId: String, cle: String? = nil) async throws -> RemisePeriscolaire {
        try await post("/periscolaire/seances/\(seg(seanceId))/remise", ["eleve_id": eleveId, "personne_id": personneId], cle: cle)
    }
}

public enum PeriscolaireRemise {
    public static func libelle(_ p: PersonneHabilitee) -> String {
        "\(p.prenom ?? "") \(p.nom)".trimmingCharacters(in: .whitespaces) + " (\(p.relation))"
    }
    public static func intention(seanceId: String, eleveId: String) -> String { "per-remise:\(seanceId):\(eleveId)" }
    public static let aucune = "Personne n'est habilité à reprendre l'enfant aujourd'hui. Prévenez la direction."
}

// MARK: - Perturbations du jour (T1)

public struct PerturbationTransport: Decodable, Equatable, Identifiable, Sendable {
    public let avisId: String
    public let ligneLibelle: String
    public let nature: String
    public let retardMinutes: Int?
    public let elevesConcernes: Int
    public var id: String { avisId }
    public init(avisId: String = "a", ligneLibelle: String, nature: String, retardMinutes: Int? = nil, elevesConcernes: Int) {
        self.avisId = avisId; self.ligneLibelle = ligneLibelle; self.nature = nature
        self.retardMinutes = retardMinutes; self.elevesConcernes = elevesConcernes
    }
}

public extension ApiClient {
    func perturbationsTransport() async throws -> [PerturbationTransport] { try await get("/transports/perturbations") }
}

public enum PerturbationsTransport {
    public static func libelle(_ p: PerturbationTransport) -> String {
        let quoi: String
        switch p.nature {
        case "annulee": quoi = "ligne annulée"
        case "retard": quoi = "retard d'environ \(p.retardMinutes ?? 0) min"
        case "greve": quoi = "grève"
        case "intemperies": quoi = "intempéries"
        case "deviation": quoi = "déviation"
        default: quoi = "perturbation"
        }
        return "\(p.ligneLibelle) : \(quoi) (\(p.elevesConcernes) élève\(p.elevesConcernes > 1 ? "s" : ""))"
    }
}
