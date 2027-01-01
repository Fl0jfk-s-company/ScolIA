import Foundation

// Examens, côté famille (socle 38 : convocations EX6, certifications EX14, cérémonie de remise EX15), miroir de
// `Examens.kt`. Sources : `ent-db/src/examens_ex6.rs` (`Convocation`, `GET /examens/mes-convocations`), `examens_ex14.rs`
// (`MonPassage`, `GET /examens/eleves/{id}/certifications`), `examens_ex15.rs` (`MonInvitation`,
// `GET /examens/eleves/{id}/invitations`). **Lecture seule** : l'accord de publication, l'opposition au droit à l'image et
// la réponse à l'invitation se font sur le web (D-003). Le serveur juge qui peut lire. Rien en cache hors ligne.
// Résultats (EX13) : seuls les résultats **publiés** à la date nationale (R-EX25) arrivent ici, le serveur filtre.

/// Une épreuve d'un calendrier publié (`GET /examens/mes-epreuves`) : connue avant la salle.
public struct EpreuveCalendrierExamen: Decodable, Equatable, Sendable {
    public let eleveId: String?
    public let session: String
    public let libelle: String
    /// Instant UTC (ISO 8601).
    public let debut: String
    public let dureeMinutes: Int
    public let materiel: String?
}

/// Une convocation : jour, heure, salle, table, matériel, aménagements prévus.
public struct ConvocationExamen: Decodable, Equatable, Sendable {
    public let eleveId: String
    public let libelle: String
    /// Instant UTC (ISO 8601).
    public let debut: String
    public let dureeMinutes: Int
    public let salle: String
    public let numeroTable: Int
    public let materiel: String?
    /// R-EX17 : l'épreuve a changé depuis sa première publication.
    public let modifiee: Bool
    public let mesures: [String]
    public init(eleveId: String, libelle: String, debut: String, dureeMinutes: Int, salle: String = "", numeroTable: Int = 0, materiel: String? = nil, modifiee: Bool = false, mesures: [String] = []) {
        self.eleveId = eleveId; self.libelle = libelle; self.debut = debut; self.dureeMinutes = dureeMinutes; self.salle = salle
        self.numeroTable = numeroTable; self.materiel = materiel; self.modifiee = modifiee; self.mesures = mesures
    }
    enum CodingKeys: String, CodingKey { case eleveId, libelle, debut, dureeMinutes, salle, numeroTable, materiel, modifiee, mesures }
    public init(from d: Decoder) throws {
        let c = try d.container(keyedBy: CodingKeys.self)
        eleveId = try c.decode(String.self, forKey: .eleveId)
        libelle = try c.decode(String.self, forKey: .libelle)
        debut = try c.decode(String.self, forKey: .debut)
        dureeMinutes = try c.decode(Int.self, forKey: .dureeMinutes)
        salle = try c.decodeIfPresent(String.self, forKey: .salle) ?? ""
        numeroTable = try c.decodeIfPresent(Int.self, forKey: .numeroTable) ?? 0
        materiel = try c.decodeIfPresent(String.self, forKey: .materiel)
        modifiee = try c.decodeIfPresent(Bool.self, forKey: .modifiee) ?? false
        mesures = try c.decodeIfPresent([String].self, forKey: .mesures) ?? []
    }
}

/// Un passage de certification non annulé.
public struct PassageCertification: Decodable, Equatable, Identifiable, Sendable {
    public let passageId: String
    public let eleveId: String
    public let certification: String
    public let passeLe: String
    public let resultat: String
    public let niveau: String?
    public let attestationId: String?
    public let attestationLe: String?
    public var id: String { passageId }
    public init(passageId: String, eleveId: String, certification: String, passeLe: String, resultat: String, niveau: String? = nil, attestationId: String? = nil, attestationLe: String? = nil) {
        self.passageId = passageId; self.eleveId = eleveId; self.certification = certification; self.passeLe = passeLe
        self.resultat = resultat; self.niveau = niveau; self.attestationId = attestationId; self.attestationLe = attestationLe
    }
}

/// Une invitation à la cérémonie de remise.
public struct InvitationCeremonie: Decodable, Equatable, Identifiable, Sendable {
    public let ceremonieId: String
    public let titre: String
    public let lieu: String?
    public let aLieuLe: String
    public let etat: String
    public let presence: String
    public let accordResponsable: Bool
    public let opposition: Bool
    public let majeur: Bool
    public var id: String { ceremonieId }
    public init(ceremonieId: String, titre: String, lieu: String? = nil, aLieuLe: String, etat: String, presence: String = "attendue", accordResponsable: Bool = false, opposition: Bool = false, majeur: Bool = false) {
        self.ceremonieId = ceremonieId; self.titre = titre; self.lieu = lieu; self.aLieuLe = aLieuLe; self.etat = etat
        self.presence = presence; self.accordResponsable = accordResponsable; self.opposition = opposition; self.majeur = majeur
    }
    enum CodingKeys: String, CodingKey { case ceremonieId, titre, lieu, aLieuLe, etat, presence, accordResponsable, opposition, majeur }
    public init(from d: Decoder) throws {
        let c = try d.container(keyedBy: CodingKeys.self)
        ceremonieId = try c.decode(String.self, forKey: .ceremonieId)
        titre = try c.decode(String.self, forKey: .titre)
        lieu = try c.decodeIfPresent(String.self, forKey: .lieu)
        aLieuLe = try c.decode(String.self, forKey: .aLieuLe)
        etat = try c.decode(String.self, forKey: .etat)
        presence = try c.decodeIfPresent(String.self, forKey: .presence) ?? "attendue"
        accordResponsable = try c.decodeIfPresent(Bool.self, forKey: .accordResponsable) ?? false
        opposition = try c.decodeIfPresent(Bool.self, forKey: .opposition) ?? false
        majeur = try c.decodeIfPresent(Bool.self, forKey: .majeur) ?? false
    }
}

/// Un passage d'oral (`GET /examens/oral/mes-passages`, EX10) ; ne porte pas l'élève, le serveur ne renvoie que ceux de la famille.
public struct PassageOral: Decodable, Equatable, Sendable {
    public let epreuveId: String
    public let candidatId: String
    public let jury: String
    public let debut: String
    public let fin: String
    public let salleEpreuveId: String?
    public let etat: String
    public init(epreuveId: String, candidatId: String, jury: String, debut: String, fin: String, salleEpreuveId: String? = nil, etat: String = "planifie") {
        self.epreuveId = epreuveId; self.candidatId = candidatId; self.jury = jury; self.debut = debut; self.fin = fin
        self.salleEpreuveId = salleEpreuveId; self.etat = etat
    }
}

/// Un résultat officiel **publié** (`GET /examens/mes-resultats`, EX13) : décision, mention et moyenne si communiquée.
public struct ResultatExamen: Decodable, Equatable, Identifiable, Sendable {
    public let eleveId: String
    public let examenCode: String
    public let sessionLibelle: String
    public let decision: String
    public let mention: String?
    public let moyenne: Double?
    /// Date nationale de résultat (AAAA-MM-JJ).
    public let dateResultat: String
    public var id: String { "\(eleveId)|\(examenCode)|\(sessionLibelle)" }
    public init(eleveId: String, examenCode: String, sessionLibelle: String, decision: String, mention: String? = nil, moyenne: Double? = nil, dateResultat: String) {
        self.eleveId = eleveId; self.examenCode = examenCode; self.sessionLibelle = sessionLibelle; self.decision = decision
        self.mention = mention; self.moyenne = moyenne; self.dateResultat = dateResultat
    }
}

public enum Examens {
    /// Aucune lecture ne doit passer par le cache hors ligne.
    public static let prefixeChemins = "/examens/"

    public static let mentionWeb = "L'accord de publication, l'opposition au droit à l'image et la réponse à l'invitation se font sur le web."

    public static let mentionOraux = "Les passages d'oral concernent tous vos enfants ; le serveur n'indique pas lequel. Aucune note n'est affichée ici."

    private static func instant(_ iso: String) -> Date? {
        let avecFraction = ISO8601DateFormatter()
        avecFraction.formatOptions = [.withInternetDateTime, .withFractionalSeconds]
        if let d = avecFraction.date(from: iso) { return d }
        let simple = ISO8601DateFormatter()
        simple.formatOptions = [.withInternetDateTime]
        return simple.date(from: iso)
    }

    /// Instant UTC → « 18/06/2026 à 09:30 » (heure de Paris) ; la chaîne d'origine si elle est illisible.
    public static func dateHeure(_ iso: String) -> String {
        guard let d = instant(iso) else { return iso }
        let f = DateFormatter()
        f.locale = Locale(identifier: "en_US_POSIX")
        f.timeZone = TimeZone(identifier: "Europe/Paris")
        f.dateFormat = "dd/MM/yyyy 'à' HH:mm"
        return f.string(from: d)
    }

    /// « 1 h 30 », « 2 h », « 45 min ».
    public static func duree(_ minutes: Int) -> String {
        if minutes < 60 { return "\(minutes) min" }
        if minutes % 60 == 0 { return "\(minutes / 60) h" }
        return "\(minutes / 60) h " + String(format: "%02d", minutes % 60)
    }

    /// Convocations de l'enfant, dans l'ordre chronologique (ordre stable à égalité).
    public static func convocationsDe(_ eleveId: String, _ l: [ConvocationExamen]) -> [ConvocationExamen] {
        let filtrees = l.enumerated().filter { $0.element.eleveId == eleveId }
        return filtrees.sorted { a, b in
            let da = instant(a.element.debut) ?? Date(timeIntervalSince1970: 0)
            let db = instant(b.element.debut) ?? Date(timeIntervalSince1970: 0)
            return da != db ? da < db : a.offset < b.offset
        }.map(\.element)
    }

    /// Épreuves du calendrier de l'enfant, dans l'ordre chronologique.
    public static func calendrierDe(_ eleveId: String, _ l: [EpreuveCalendrierExamen]) -> [EpreuveCalendrierExamen] {
        l.filter { $0.eleveId == eleveId }.sorted { (instant($0.debut) ?? .distantPast) < (instant($1.debut) ?? .distantPast) }
    }

    public static func detailEpreuve(_ e: EpreuveCalendrierExamen) -> String {
        let base = "\(dateHeure(e.debut)) · \(duree(e.dureeMinutes)) · \(e.session)"
        guard let m = e.materiel, !m.isEmpty else { return base }
        return "\(base) · Matériel : \(m)"
    }

    public static func detailConvocation(_ c: ConvocationExamen) -> String {
        let salle = c.salle.isEmpty ? "Salle à venir" : "Salle \(c.salle)" + (c.numeroTable > 0 ? ", table \(c.numeroTable)" : "")
        return "\(dateHeure(c.debut)) · \(duree(c.dureeMinutes)) · \(salle)"
    }

    /// Matériel, aménagements prévus et mention « modifiée », en lignes courtes.
    public static func complementsConvocation(_ c: ConvocationExamen) -> [String] {
        var r: [String] = []
        if c.modifiee { r.append("Modifiée depuis la première publication") }
        if let m = c.materiel, !m.trimmingCharacters(in: .whitespaces).isEmpty { r.append("Matériel : \(m)") }
        if !c.mesures.isEmpty { r.append("Aménagements prévus : " + c.mesures.joined(separator: ", ")) }
        return r
    }

    /// Passages d'oral dans l'ordre chronologique (ordre stable à égalité).
    public static func ordonnerPassagesOraux(_ l: [PassageOral]) -> [PassageOral] {
        l.enumerated().sorted { a, b in
            let da = instant(a.element.debut) ?? Date(timeIntervalSince1970: 0)
            let db = instant(b.element.debut) ?? Date(timeIntervalSince1970: 0)
            return da != db ? da < db : a.offset < b.offset
        }.map(\.element)
    }

    public static func detailPassageOral(_ p: PassageOral) -> String {
        let fin = dateHeure(p.fin).components(separatedBy: " à ").last ?? ""
        let creneau = fin.isEmpty ? dateHeure(p.debut) : "\(dateHeure(p.debut)) – \(fin)"
        return "\(creneau) · \(p.jury)"
    }

    public static func libelleEtatPassageOral(_ e: String) -> String {
        switch e {
        case "passe": return "Passé"
        case "absent": return "Absent"
        default: return "Planifié"
        }
    }

    public static func libelleResultat(_ r: String) -> String {
        switch r {
        case "reussi": return "Réussi"
        case "echoue": return "Non réussi"
        case "absent": return "Absent"
        default: return r
        }
    }

    /// Passages du plus récent au plus ancien.
    public static func ordonnerPassages(_ l: [PassageCertification]) -> [PassageCertification] {
        l.sorted { $0.passeLe > $1.passeLe }
    }

    public static func detailPassage(_ p: PassageCertification) -> String {
        var parts = ["Passé le " + p.passeLe.prefix(10).split(separator: "-").reversed().joined(separator: "/")]
        if let n = p.niveau, !n.trimmingCharacters(in: .whitespaces).isEmpty { parts.append("niveau \(n)") }
        if p.attestationLe != nil { parts.append("attestation disponible") }
        return parts.joined(separator: " · ")
    }

    public static func libelleDecision(_ d: String) -> String {
        switch d {
        case "admis": return "Admis"
        case "ajourne": return "Ajourné"
        case "second_groupe": return "Second groupe"
        case "admis_apres_second_groupe": return "Admis après le second groupe"
        case "absent": return "Absent"
        default: return d
        }
    }

    public static func libelleMention(_ m: String) -> String {
        switch m {
        case "assez_bien": return "Mention assez bien"
        case "bien": return "Mention bien"
        case "tres_bien": return "Mention très bien"
        case "felicitations": return "Mention très bien avec les félicitations du jury"
        default: return m
        }
    }

    /// Résultats de l'enfant, du plus récent au plus ancien (ordre stable à égalité).
    public static func resultatsDe(_ eleveId: String, _ l: [ResultatExamen]) -> [ResultatExamen] {
        l.enumerated().filter { $0.element.eleveId == eleveId }.sorted { a, b in
            a.element.dateResultat != b.element.dateResultat ? a.element.dateResultat > b.element.dateResultat : a.offset < b.offset
        }.map(\.element)
    }

    public static func titreResultat(_ r: ResultatExamen) -> String { "\(r.examenCode) · \(r.sessionLibelle)" }

    /// « Résultat du 05/07/2026 · Mention bien · moyenne 14,25 » ; la moyenne n'est montrée que si elle est communiquée.
    public static func detailResultat(_ r: ResultatExamen) -> String {
        var parts = ["Résultat du " + r.dateResultat.prefix(10).split(separator: "-").reversed().joined(separator: "/")]
        if let m = r.mention, !m.trimmingCharacters(in: .whitespaces).isEmpty { parts.append(libelleMention(m)) }
        if let x = r.moyenne { parts.append("moyenne " + String(format: "%.2f", x).replacingOccurrences(of: ".", with: ",")) }
        return parts.joined(separator: " · ")
    }

    public static func libelleEtatCeremonie(_ e: String) -> String {
        switch e {
        case "convoquee": return "Convocations envoyées"
        case "tenue": return "Tenue"
        case "annulee": return "Annulée"
        default: return "En préparation"
        }
    }

    public static func libellePresence(_ p: String) -> String {
        switch p {
        case "confirmee": return "Présence confirmée"
        case "declinee": return "Ne viendra pas"
        default: return "Réponse attendue"
        }
    }

    /// Invitations à venir d'abord (par date croissante), puis les cérémonies passées ou annulées.
    public static func ordonnerInvitations(_ l: [InvitationCeremonie]) -> [InvitationCeremonie] {
        func close(_ i: InvitationCeremonie) -> Bool { i.etat == "tenue" || i.etat == "annulee" }
        return l.enumerated().sorted { a, b in
            if close(a.element) != close(b.element) { return !close(a.element) }
            if a.element.aLieuLe != b.element.aLieuLe { return a.element.aLieuLe < b.element.aLieuLe }
            return a.offset < b.offset
        }.map(\.element)
    }

    public static func detailInvitation(_ i: InvitationCeremonie) -> String {
        let lieu = (i.lieu?.trimmingCharacters(in: .whitespaces)).flatMap { $0.isEmpty ? nil : " · \($0)" } ?? ""
        return "\(dateHeure(i.aLieuLe))\(lieu) · \(libelleEtatCeremonie(i.etat))"
    }

    /// Ce que la famille a décidé, en lignes courtes (l'accord ne concerne que les mineurs).
    public static func decisionsInvitation(_ i: InvitationCeremonie) -> [String] {
        var r = [libellePresence(i.presence)]
        if !i.majeur { r.append(i.accordResponsable ? "Accord de publication donné" : "Accord de publication non donné") }
        r.append(i.opposition ? "Opposition au droit à l'image déposée" : "Aucune opposition déposée")
        return r
    }
}

/// Une inscription à un examen national (`GET /examens/mes-inscriptions`, EX12). La signature se fait sur le web.
public struct InscriptionExamen: Decodable, Equatable, Identifiable, Sendable {
    public let inscriptionId: String
    public let eleveId: String
    public let examen: String
    public let serie: String?
    public let etat: String
    public let options: [String]
    public let dejaSigneeParMoi: Bool
    public let signee: Bool
    public let peutSigner: Bool
    public var id: String { inscriptionId }
}

public extension Examens {
    static func libelleExamen(_ code: String) -> String {
        switch code {
        case "dnb": return "Diplôme national du brevet"
        case "bac_general": return "Baccalauréat général"
        case "bac_techno": return "Baccalauréat technologique"
        case "bac_pro": return "Baccalauréat professionnel"
        case "eam": return "Épreuve anticipée de mathématiques"
        case "cap": return "CAP"
        default: return "Autre examen"
        }
    }

    /// Ce qu'il reste à faire, en une ligne.
    static func etatInscription(_ i: InscriptionExamen) -> String {
        if i.peutSigner { return "À signer sur le web" }
        if i.etat == "confirmee" {
            if i.signee { return "Confirmation signée" }
            return i.dejaSigneeParMoi ? "Vous avez signé, une autre signature manque" : "Signature attendue"
        }
        return i.etat == "deposee" ? "Dépôt déclaré par l'établissement" : "En préparation au secrétariat"
    }

    static func inscriptionsDe(_ eleveId: String, _ l: [InscriptionExamen]) -> [InscriptionExamen] { l.filter { $0.eleveId == eleveId } }
}

public extension ApiClient {
    /// `GET /examens/mes-inscriptions` : les inscriptions de l'élève ou des enfants mineurs du responsable.
    func mesInscriptionsExamens() async throws -> [InscriptionExamen] { try await get("/examens/mes-inscriptions") }
    /// `GET /examens/mes-epreuves` : les épreuves des calendriers publiés.
    func mesEpreuvesExamens() async throws -> [EpreuveCalendrierExamen] { try await get("/examens/mes-epreuves") }
    /// `GET /examens/mes-convocations` : les convocations de l'élève ou de tous les enfants du responsable.
    func mesConvocationsExamens() async throws -> [ConvocationExamen] { try await get("/examens/mes-convocations") }
    /// `GET /examens/oral/mes-passages` : les passages d'oral de l'élève ou de tous ses enfants (aucune note).
    func mesPassagesOraux() async throws -> [PassageOral] { try await get("/examens/oral/mes-passages") }

    /// `GET /examens/mes-resultats` : les résultats publiés de l'élève ou de tous les enfants du responsable (le serveur filtre).
    func mesResultatsExamens() async throws -> [ResultatExamen] { try await get("/examens/mes-resultats") }
    func certificationsEleve(_ eleveId: String) async throws -> [PassageCertification] { try await get("/examens/eleves/\(seg(eleveId))/certifications") }
    func invitationsEleve(_ eleveId: String) async throws -> [InvitationCeremonie] { try await get("/examens/eleves/\(seg(eleveId))/invitations") }
}

// MARK: - Module (registre)

extension Module {
    /// Examens (socle 38) : convocations, résultats publiés, certifications, cérémonie de remise ; lecture, pour la famille et l'élève.
    public static let examens = Module(id: "examens", titre: "Examens", ordre: 207, symbole: "graduationcap")
}

extension DeclarationModule {
    public static let examens = DeclarationModule(.examens) { $0.profil == .famille || $0.profil == .eleve }
}
