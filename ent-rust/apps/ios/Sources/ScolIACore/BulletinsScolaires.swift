import Foundation

// Bulletins scolaires de l'enfant, côté famille (socle 23, lot B12 « mes bulletins »), miroir de `BulletinsScolaires.kt`.
// Sources : `ent-types/src/evaluations.rs`, routes `GET /evaluations/eleves/{id}/bulletins` et `GET /evaluations/bulletins/{id}` :
// la famille ne reçoit que les versions **publiées**. **Lecture seule** (hors la demande d'explication, BUL-260), rien en
// cache hors ligne ; le PDF est rendu dans l'appli.

public struct BulletinEleve: Decodable, Equatable, Sendable, Identifiable {
    public let id: String
    public let periodeId: String?
    public let version: Int?
    public let statut: String?
    public let publieLe: String?
    public let motif: String?
    public init(id: String, periodeId: String? = nil, version: Int? = 1, statut: String? = "publie", publieLe: String? = nil, motif: String? = nil) {
        self.id = id; self.periodeId = periodeId; self.version = version; self.statut = statut; self.publieLe = publieLe; self.motif = motif
    }
}

/// Une période validée du livret du premier degré : des libellés, rien d'autre.
public struct LivretFamille: Decodable, Equatable, Sendable {
    public let annee: String
    public let periode: String
    public let viseLe: String
    public let domaines: [LigneLivretFamille]
    public let appreciation: String?
}

public struct LigneLivretFamille: Decodable, Equatable, Sendable {
    public let domaine: String
    public let maitrise: String
}

public struct LigneBulletin: Decodable, Equatable, Sendable {
    public let matiere: String
    public let coef: Double?
    public let moyenne: Double?
    public let moyenneClasse: Double?
    public let appreciation: String?
    public var professeur: String? = nil
    public var evolution: Double? = nil
    public var elements: [String]? = nil
    public var synthese: String? = nil
}

public struct ProjetBulletin: Decodable, Equatable, Sendable {
    public let genre: String
    public let intitule: String
}

public struct StageBulletin: Decodable, Equatable, Sendable {
    public let du: String
    public let au: String
    public let lieu: String
    public init(du: String, au: String, lieu: String) { self.du = du; self.au = au; self.lieu = lieu }
}

public struct BilanCycleBulletin: Decodable, Equatable, Sendable {
    public let cycle: String
    public let domaines: [[String]]
}

/// Rubriques hors notes, figées avec le bulletin ; une liste vide ou absente ne s'affiche pas.
public struct RubriquesBulletin: Decodable, Equatable, Sendable {
    public var projets: [ProjetBulletin]? = nil
    public var stages: [StageBulletin]? = nil
    public var attestations: [String]? = nil
    public var accompagnements: [String]? = nil
    public var bilanCycle: BilanCycleBulletin? = nil
    public init(projets: [ProjetBulletin]? = nil, stages: [StageBulletin]? = nil, attestations: [String]? = nil, accompagnements: [String]? = nil, bilanCycle: BilanCycleBulletin? = nil) {
        self.projets = projets; self.stages = stages; self.attestations = attestations
        self.accompagnements = accompagnements; self.bilanCycle = bilanCycle
    }
}

/// Ce que l'établissement a choisi d'afficher, figé avec le bulletin ; absent des bulletins antérieurs.
public struct PresentationBulletin: Decodable, Equatable, Sendable {
    public var sansNote: Bool? = nil
    public var coefficients: Bool? = nil
    public var moyenneGenerale: Bool? = nil
    public var absences: Bool? = nil
    public var retards: Bool? = nil
    public var rang: Int? = nil
    public var effectifClasse: Int? = nil
    public var evolutionGenerale: Double? = nil
    public var professeurPrincipal: String? = nil
}

public struct ConseilBulletin: Decodable, Equatable, Sendable {
    public let appreciation: String?
    public let mention: String?
    public let avisOrientation: String?
}

public struct ContenuBulletin: Decodable, Equatable, Sendable {
    public let elevePrenom: String?
    public let eleveNom: String?
    public let classe: String?
    public let periodeLibelle: String?
    public let lignes: [LigneBulletin]?
    public let moyenneGenerale: Double?
    public let moyenneGeneraleClasse: Double?
    public let appreciationGenerale: String?
    public let conseil: ConseilBulletin?
    public let absences: Int?
    public let absencesNonJustifiees: Int?
    public let retards: Int?
    public var presentation: PresentationBulletin? = nil
    public var rubriques: RubriquesBulletin? = nil
}

public struct DetailBulletin: Decodable, Equatable, Sendable {
    public let bulletin: BulletinEleve
    public let contenu: ContenuBulletin
}

public struct DemandeExplication: Decodable, Equatable, Sendable, Identifiable {
    public let id: String
    public let bulletinId: String?
    public let cible: String?
    public let matiere: String?
    public let message: String?
    public let etat: String?
    public let reponse: String?
    public let creeLe: String?
    public init(id: String, bulletinId: String? = nil, cible: String? = "autre", matiere: String? = nil, message: String? = nil, etat: String? = "ouverte", reponse: String? = nil, creeLe: String? = nil) {
        self.id = id; self.bulletinId = bulletinId; self.cible = cible; self.matiere = matiere; self.message = message
        self.etat = etat; self.reponse = reponse; self.creeLe = creeLe
    }
}

public struct SaisieDemandeExplication: Encodable, Equatable, Sendable {
    public let cible: String
    public let matiere: String?
    public let message: String
}

/// Logique d'écran pure (testée hors iOS). Le serveur décide de tout ; l'appli n'affiche que le bulletin figé.
public enum BulletinsScolaires {
    public static let prefixeChemins = "/evaluations/"

    public static let longueurMessage = 1000
    public static let longueurMatiere = 120
    public static let mentionSante = "Ne donnez pas d'information de santé dans ce message."

    /// Les objets d'une demande (mêmes valeurs que le serveur).
    public static let cibles: [(code: String, libelle: String)] = [
        ("appreciation", "Une appréciation"), ("mention", "La mention"), ("moyenne", "Une moyenne"), ("autre", "Autre chose"),
    ]

    public static func libelleCible(_ c: String?) -> String { cibles.first { $0.code == c }?.libelle ?? "Autre chose" }

    /// Corps à envoyer, ou `nil` si le message est vide ou trop long (le serveur juge de toute façon).
    public static func composer(cible: String, matiere: String, message: String) -> SaisieDemandeExplication? {
        let m = message.trimmingCharacters(in: .whitespacesAndNewlines)
        if m.isEmpty || m.count > longueurMessage { return nil }
        let k = cibles.contains { $0.code == cible } ? cible : "autre"
        let mat = String(matiere.trimmingCharacters(in: .whitespacesAndNewlines).prefix(longueurMatiere))
        return SaisieDemandeExplication(cible: k, matiere: mat.isEmpty ? nil : mat, message: m)
    }

    public static func etat(_ d: DemandeExplication) -> String { d.etat == "repondue" ? "Réponse reçue" : "En attente de réponse" }

    public static func intitule(_ d: DemandeExplication) -> String {
        let m = d.matiere?.trimmingCharacters(in: .whitespacesAndNewlines) ?? ""
        return libelleCible(d.cible) + (m.isEmpty ? "" : " · \(m)")
    }

    /// Même bulletin, même objet, même message : même clé tant que l'issue est incertaine (aucune demande en double).
    public static func intention(_ id: String, _ c: SaisieDemandeExplication) -> String { "bulletin-demande:\(id):\(c.cible):\(c.message)" }

    public static let messagePdfIllisible = "Le bulletin n'a pas pu être affiché."

    /// Le bulletin en PDF (copie figée de la version publiée).
    public static func pdf(_ id: String) -> String { "/evaluations/bulletins/\(id)/pdf" }

    /// `12,5` ; `—` sans note (un chiffre n'est jamais inventé).
    public static func note(_ n: Double?) -> String {
        guard let n else { return "—" }
        var t = String(format: "%.2f", locale: Locale(identifier: "en_US_POSIX"), n).replacingOccurrences(of: ".", with: ",")
        while t.hasSuffix("0") { t.removeLast() }
        if t.hasSuffix(",") { t.removeLast() }
        return t
    }

    /// Les plus récents d'abord (date de publication), puis version décroissante ; ordre stable.
    public static func ordonner(_ l: [BulletinEleve]) -> [BulletinEleve] {
        l.sorted { a, b in
            let pa = a.publieLe ?? "", pb = b.publieLe ?? ""
            if pa != pb { return pa > pb }
            let va = a.version ?? 1, vb = b.version ?? 1
            if va != vb { return va > vb }
            return a.id < b.id
        }
    }

    public static func titre(_ b: BulletinEleve) -> String { "Bulletin" + ((b.version ?? 1) > 1 ? " (version \(b.version ?? 1))" : "") }

    public static func detail(_ b: BulletinEleve) -> String {
        let d = (b.publieLe ?? "").prefix(10).split(separator: "-")
        return d.count == 3 ? "Publié le \(d[2])/\(d[1])/\(d[0])" : "Publié"
    }

    /// `+0,5`, `−1,2`, `=` : écart avec la période précédente.
    public static func ecart(_ x: Double) -> String { x > 0 ? "+\(note(x))" : x < 0 ? "−\(note(-x))" : "=" }

    public static func matiere(_ l: LigneBulletin) -> String { l.matiere + (l.professeur.map { " (\($0))" } ?? "") }

    public static func ligne(_ l: LigneBulletin, _ p: PresentationBulletin? = nil) -> String {
        let sansNote = p?.sansNote == true
        var r: [String] = []
        if !sansNote { r.append(note(l.moyenne) + (l.evolution.map { " (\(ecart($0)))" } ?? "")) }
        if let c = l.moyenneClasse { r.append("classe \(note(c))") }
        if p?.coefficients != false && !sansNote { r.append("coef. \(note(l.coef ?? 1))") }
        return r.joined(separator: " · ")
    }

    /// `2026-11-09` en `09/11/2026`.
    public static func jour(_ d: String) -> String {
        let p = d.split(separator: "-")
        return p.count == 3 ? "\(p[2])/\(p[1])/\(p[0])" : d
    }

    public static func travaille(_ l: LigneBulletin) -> String? {
        var t: [String] = []
        if let e = l.elements, !e.isEmpty { t.append("Travaillé : \(e.joined(separator: " ; "))") }
        if let s = l.synthese { t.append("Compétences : \(s)") }
        return t.isEmpty ? nil : t.joined(separator: "\n")
    }

    public static func rubriques(_ r: RubriquesBulletin?) -> [String] {
        guard let r else { return [] }
        var l: [String] = []
        for p in r.projets ?? [] { l.append("\(p.genre) : \(p.intitule)") }
        for s in r.stages ?? [] { l.append("Stage du \(jour(s.du)) au \(jour(s.au)) : \(s.lieu)") }
        if let b = r.bilanCycle {
            l.append("Bilan de fin de \(b.cycle)")
            for d in b.domaines where d.count == 2 { l.append("\(d[0]) : \(d[1])") }
        }
        for a in r.attestations ?? [] { l.append("Attestation : \(a)") }
        if let a = r.accompagnements, !a.isEmpty { l.append("Accompagnements : \(a.joined(separator: " · "))") }
        return l
    }

    /// Lignes de synthèse : moyenne générale, assiduité, avis du conseil. Ce qui n'est pas affiché n'apparaît pas.
    public static func synthese(_ c: ContenuBulletin) -> [String] {
        func net(_ s: String?) -> String? {
            guard let t = s?.trimmingCharacters(in: .whitespacesAndNewlines), !t.isEmpty else { return nil }
            return t
        }
        let p = c.presentation
        var r: [String] = []
        if p?.moyenneGenerale != false {
            r.append("Moyenne générale : \(note(c.moyenneGenerale))" + (p?.evolutionGenerale.map { " (\(ecart($0)))" } ?? "")
                + (c.moyenneGeneraleClasse.map { " (classe \(note($0)))" } ?? ""))
        }
        if let rang = p?.rang, let n = p?.effectifClasse { r.append("Rang : \(rang) sur \(n)") }
        var vie: [String] = []
        if p?.absences != false {
            vie.append("\(p != nil ? "Demi-journées d'absence" : "Absences") : \(c.absences ?? 0) dont \(c.absencesNonJustifiees ?? 0) non justifiées")
        }
        if p?.retards != false { vie.append("\(vie.isEmpty ? "Retards" : "retards") : \(c.retards ?? 0)") }
        if !vie.isEmpty { r.append(vie.joined(separator: " · ")) }
        if let pp = net(p?.professeurPrincipal) { r.append("Professeur principal : \(pp)") }
        if let a = net(c.appreciationGenerale) { r.append("Appréciation générale : \(a)") }
        if let k = c.conseil {
            if let m = net(k.mention) { r.append("Mention : \(m)") }
            if let a = net(k.appreciation) { r.append("Conseil de classe : \(a)") }
            if let o = net(k.avisOrientation) { r.append("Avis d'orientation : \(o)") }
        }
        r += rubriques(c.rubriques)
        return r
    }
}

public extension ApiClient {
    /// `GET /evaluations/eleves/{id}/bulletins` : versions publiées pour la famille.
    func bulletinsEleve(_ eleveId: String) async throws -> [BulletinEleve] { try await get("/evaluations/eleves/\(seg(eleveId))/bulletins") }
    /// `GET /ecoles/famille/livret/{eleve}` : périodes validées du livret (vide au second degré).
    func livretFamille(_ eleveId: String) async throws -> [LivretFamille] { try await get("/ecoles/famille/livret/\(seg(eleveId))") }
    /// `GET /evaluations/bulletins/{id}/pdf` : octets du PDF, en mémoire seulement ; le serveur juge le droit (404 neutre sinon).
    func livretFamillePdf(_ eleveId: String) async throws -> Data { try await envoyer("GET", "/ecoles/famille/livret/\(seg(eleveId))/pdf", corps: nil) }
    func bulletinPdf(_ id: String) async throws -> Data { try await envoyer("GET", "/evaluations/bulletins/\(seg(id))/pdf", corps: nil) }
    /// `GET /evaluations/bulletins/{id}` : le bulletin figé ; « introuvable » hors lien parent-enfant.
    func detailBulletin(_ id: String) async throws -> DetailBulletin { try await get("/evaluations/bulletins/\(seg(id))") }
    /// `GET /evaluations/bulletins/{id}/demandes` : mes demandes d'explication sur ce bulletin, et les réponses.
    func demandesBulletin(_ id: String) async throws -> [DemandeExplication] { try await get("/evaluations/bulletins/\(seg(id))/demandes") }
    /// `POST /evaluations/bulletins/{id}/demandes` : pose une demande ; `cle` rejouée par l'appelant en cas de doute.
    func demanderExplication(_ id: String, _ corps: SaisieDemandeExplication, cle: String? = nil) async throws -> DemandeExplication {
        try decoder(try await envoyer("POST", "/evaluations/bulletins/\(seg(id))/demandes", corps: try Self.encodeur.encode(corps), cle: cle))
    }
}

// MARK: - Module (registre)

extension Module {
    /// Bulletins scolaires (socle 23) : bulletins publiés des enfants ; lecture, pour les familles et les élèves.
    public static let bulletins = Module(id: "bulletins", titre: "Bulletins", ordre: 206, symbole: "doc.text")
}

extension DeclarationModule {
    public static let bulletins = DeclarationModule(.bulletins) { $0.profil == .famille || $0.profil == .eleve }
}
