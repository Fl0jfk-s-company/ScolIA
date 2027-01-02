import Foundation

// Vie scolaire de l'enfant, côté famille (socle 20 : discipline D2, D3, D8), miroir de `DisciplineFamille.kt`.
// Sources : `ent-db/src/discipline_d2.rs` (`PunitionFamille`), `discipline_d3.rs` (`ProcedureFamille`, `SanctionFamille`),
// `discipline_d8.rs` (`SuiviFamille`). Écritures, toujours après confirmation : **contester une punition** et **déposer des observations de
// défense** (ou demander un rendez-vous) par la famille ou l'élève destinataire ; signature et ouverture des pièces (passkey)
// se font sur le web (D-003). Le serveur juge le délai et le droit ; le mobile ne contourne rien. Le serveur ne rend que la part de l'enfant, états en mots simples, et refuse sans le droit
// `peut_voir_vs` du lien. Rien en cache hors ligne.

public struct PunitionFamille: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let numero: String
    public let typeLibelle: String
    public let motif: String
    public let travail: String?
    /// Date ISO `2026-12-18`.
    public let echeance: String?
    /// Instant UTC.
    public let donneeLe: String
    public let etatLibelle: String
    public let retenueDebut: String?
    public let retenueFin: String?
    public let retenueLieu: String?
    public let reponse: String?
    /// La famille peut encore contester (jugé par le serveur).
    public let contestable: Bool
    public let contestationEnCours: Bool
    public init(id: String, numero: String = "", typeLibelle: String, motif: String = "", travail: String? = nil, echeance: String? = nil, donneeLe: String, etatLibelle: String = "", retenueDebut: String? = nil, retenueFin: String? = nil, retenueLieu: String? = nil, reponse: String? = nil, contestable: Bool = false, contestationEnCours: Bool = false) {
        self.id = id; self.numero = numero; self.typeLibelle = typeLibelle; self.motif = motif; self.travail = travail; self.echeance = echeance
        self.donneeLe = donneeLe; self.etatLibelle = etatLibelle; self.retenueDebut = retenueDebut; self.retenueFin = retenueFin
        self.retenueLieu = retenueLieu; self.reponse = reponse
        self.contestable = contestable; self.contestationEnCours = contestationEnCours
    }
    enum CodingKeys: String, CodingKey { case id, numero, typeLibelle, motif, travail, echeance, donneeLe, etatLibelle, retenueDebut, retenueFin, retenueLieu, reponse, contestable, contestationEnCours }
    public init(from d: Decoder) throws {
        let c = try d.container(keyedBy: CodingKeys.self)
        id = try c.decode(String.self, forKey: .id)
        numero = try c.decodeIfPresent(String.self, forKey: .numero) ?? ""
        typeLibelle = try c.decode(String.self, forKey: .typeLibelle)
        motif = try c.decodeIfPresent(String.self, forKey: .motif) ?? ""
        travail = try c.decodeIfPresent(String.self, forKey: .travail)
        echeance = try c.decodeIfPresent(String.self, forKey: .echeance)
        donneeLe = try c.decode(String.self, forKey: .donneeLe)
        etatLibelle = try c.decodeIfPresent(String.self, forKey: .etatLibelle) ?? ""
        retenueDebut = try c.decodeIfPresent(String.self, forKey: .retenueDebut)
        retenueFin = try c.decodeIfPresent(String.self, forKey: .retenueFin)
        retenueLieu = try c.decodeIfPresent(String.self, forKey: .retenueLieu)
        reponse = try c.decodeIfPresent(String.self, forKey: .reponse)
        contestable = try c.decodeIfPresent(Bool.self, forKey: .contestable) ?? false
        contestationEnCours = try c.decodeIfPresent(Bool.self, forKey: .contestationEnCours) ?? false
    }
}

public struct ContesterBody: Encodable, Equatable, Sendable {
    public let texte: String
    public init(texte: String) { self.texte = texte }
}

public struct ContestationPunition: Decodable, Equatable, Sendable {
    public let id: String
    public let echeance: String
}

public struct SanctionDisciplinaire: Decodable, Equatable, Sendable {
    public let libelle: String
    public let dureeJours: Int?
    public let debut: String?
    public let fin: String?
    public let recoursJusquAu: String?
    public init(libelle: String, dureeJours: Int? = nil, debut: String? = nil, fin: String? = nil, recoursJusquAu: String? = nil) {
        self.libelle = libelle; self.dureeJours = dureeJours; self.debut = debut; self.fin = fin; self.recoursJusquAu = recoursJusquAu
    }
}

public struct ProcedureFamille: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let numero: String
    /// Déjà en mots simples.
    public let etat: String
    public let qualite: String
    public let faitsReproches: String?
    public let finDelaiDefense: String?
    public let decisionPossibleLe: String?
    /// Le serveur autorise encore le dépôt d'observations (partie à la procédure, délai ouvert).
    public let peutDeposer: Bool
    /// Ce que l'appelant a déjà déposé dans cette procédure (jamais ce que d'autres ont déposé).
    public let mesObservations: [ObservationDeposee]
    public let sanction: SanctionDisciplinaire?
    public init(id: String, numero: String = "", etat: String, qualite: String = "", faitsReproches: String? = nil, finDelaiDefense: String? = nil, decisionPossibleLe: String? = nil, peutDeposer: Bool = false, mesObservations: [ObservationDeposee] = [], sanction: SanctionDisciplinaire? = nil) {
        self.id = id; self.numero = numero; self.etat = etat; self.qualite = qualite; self.faitsReproches = faitsReproches
        self.finDelaiDefense = finDelaiDefense; self.decisionPossibleLe = decisionPossibleLe
        self.peutDeposer = peutDeposer; self.mesObservations = mesObservations; self.sanction = sanction
    }
    enum CodingKeys: String, CodingKey { case id, numero, etat, qualite, faitsReproches, finDelaiDefense, decisionPossibleLe, peutDeposer, mesObservations, sanction }
    public init(from d: Decoder) throws {
        let c = try d.container(keyedBy: CodingKeys.self)
        id = try c.decode(String.self, forKey: .id)
        numero = try c.decodeIfPresent(String.self, forKey: .numero) ?? ""
        etat = try c.decode(String.self, forKey: .etat)
        qualite = try c.decodeIfPresent(String.self, forKey: .qualite) ?? ""
        faitsReproches = try c.decodeIfPresent(String.self, forKey: .faitsReproches)
        finDelaiDefense = try c.decodeIfPresent(String.self, forKey: .finDelaiDefense)
        decisionPossibleLe = try c.decodeIfPresent(String.self, forKey: .decisionPossibleLe)
        peutDeposer = try c.decodeIfPresent(Bool.self, forKey: .peutDeposer) ?? false
        mesObservations = try c.decodeIfPresent([ObservationDeposee].self, forKey: .mesObservations) ?? []
        sanction = try c.decodeIfPresent(SanctionDisciplinaire.self, forKey: .sanction)
    }
}

/// Observation de défense déjà versée au dossier (`DefenseVue` : seuls les champs affichés).
public struct ObservationDeposee: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    /// `ecrite` ou `rendez_vous_demande`.
    public let nature: String
    public let texte: String?
    /// Instant UTC du dépôt, daté par le serveur.
    public let creeLe: String
    public init(id: String, nature: String, texte: String? = nil, creeLe: String = "") {
        self.id = id; self.nature = nature; self.texte = texte; self.creeLe = creeLe
    }
    enum CodingKeys: String, CodingKey { case id, nature, texte, creeLe }
    public init(from d: Decoder) throws {
        let c = try d.container(keyedBy: CodingKeys.self)
        id = try c.decode(String.self, forKey: .id)
        nature = try c.decode(String.self, forKey: .nature)
        texte = try c.decodeIfPresent(String.self, forKey: .texte)
        creeLe = try c.decodeIfPresent(String.self, forKey: .creeLe) ?? ""
    }
}

/// Corps de `POST /discipline/procedures/{id}/observations`.
public struct DepotObservationsBody: Encodable, Equatable, Sendable {
    public let nature: String
    public let texte: String
    public init(nature: String, texte: String) { self.nature = nature; self.texte = texte }
}

public struct EntreeSuiviFamille: Decodable, Equatable, Sendable {
    public let nature: String
    public let tenueLe: String
    public let texte: String
    public let signeRepresentantLe: String?
    public init(nature: String, tenueLe: String, texte: String = "", signeRepresentantLe: String? = nil) {
        self.nature = nature; self.tenueLe = tenueLe; self.texte = texte; self.signeRepresentantLe = signeRepresentantLe
    }
    enum CodingKeys: String, CodingKey { case nature, tenueLe, texte, signeRepresentantLe }
    public init(from d: Decoder) throws {
        let c = try d.container(keyedBy: CodingKeys.self)
        nature = try c.decode(String.self, forKey: .nature)
        tenueLe = try c.decode(String.self, forKey: .tenueLe)
        texte = try c.decodeIfPresent(String.self, forKey: .texte) ?? ""
        signeRepresentantLe = try c.decodeIfPresent(String.self, forKey: .signeRepresentantLe)
    }
}

public struct SuiviFamille: Decodable, Equatable, Identifiable, Sendable {
    public let numero: String
    public let motif: String
    public let ouvertLe: String
    public let enCours: Bool
    public let referentNom: String?
    public let entrees: [EntreeSuiviFamille]
    public var id: String { numero }
    public init(numero: String = "", motif: String, ouvertLe: String, enCours: Bool = true, referentNom: String? = nil, entrees: [EntreeSuiviFamille] = []) {
        self.numero = numero; self.motif = motif; self.ouvertLe = ouvertLe; self.enCours = enCours; self.referentNom = referentNom; self.entrees = entrees
    }
    enum CodingKeys: String, CodingKey { case numero, motif, ouvertLe, enCours, referentNom, entrees }
    public init(from d: Decoder) throws {
        let c = try d.container(keyedBy: CodingKeys.self)
        numero = try c.decodeIfPresent(String.self, forKey: .numero) ?? ""
        motif = try c.decode(String.self, forKey: .motif)
        ouvertLe = try c.decode(String.self, forKey: .ouvertLe)
        enCours = try c.decodeIfPresent(Bool.self, forKey: .enCours) ?? true
        referentNom = try c.decodeIfPresent(String.self, forKey: .referentNom)
        entrees = try c.decodeIfPresent([EntreeSuiviFamille].self, forKey: .entrees) ?? []
    }
}

/// Logique d'écran pure (testée hors iOS). Aucune règle métier : le serveur décide.
public enum DisciplineFamille {
    public static let prefixeChemins = "/discipline/"

    public static let mentionWeb = "Signer une entrée de suivi et ouvrir les pièces se font sur le web."

    public static let sansDroit = "Vous n'avez pas accès à la vie scolaire de cet enfant."

    private static func instant(_ iso: String?) -> Date? {
        guard let iso else { return nil }
        let avecFraction = ISO8601DateFormatter()
        avecFraction.formatOptions = [.withInternetDateTime, .withFractionalSeconds]
        if let d = avecFraction.date(from: iso) { return d }
        let simple = ISO8601DateFormatter()
        simple.formatOptions = [.withInternetDateTime]
        return simple.date(from: iso)
    }

    private static func formateur(_ motif: String) -> DateFormatter {
        let f = DateFormatter()
        f.locale = Locale(identifier: "en_US_POSIX")
        f.timeZone = TimeZone(identifier: "Europe/Paris")
        f.dateFormat = motif
        return f
    }

    private static func jour(_ d: Date) -> String { formateur("dd/MM/yyyy").string(from: d) }
    private static func heure(_ d: Date) -> String { formateur("HH:mm").string(from: d) }

    /// `2026-12-18` → `18/12/2026` ; la chaîne d'origine si elle est illisible.
    public static func date(_ iso: String) -> String {
        let d = iso.prefix(10).split(separator: "-")
        return d.count == 3 ? "\(d[2])/\(d[1])/\(d[0])" : iso
    }

    /// `motif_absence` → « Motif absence » (codes serveur affichables sans libellé dédié).
    public static func lisible(_ code: String) -> String {
        let s = code.replacingOccurrences(of: "_", with: " ").trimmingCharacters(in: .whitespaces)
        return s.prefix(1).uppercased() + s.dropFirst()
    }

    /// La famille ne peut lire que si le lien porte le droit de voir la vie scolaire.
    public static func peutLire(_ e: EnfantFamille) -> Bool { e.peutVoirVs }

    public static func ordonnerPunitions(_ l: [PunitionFamille]) -> [PunitionFamille] {
        l.enumerated().sorted { a, b in
            let da = instant(a.element.donneeLe) ?? Date(timeIntervalSince1970: 0)
            let db = instant(b.element.donneeLe) ?? Date(timeIntervalSince1970: 0)
            if da != db { return da > db }
            return a.offset < b.offset
        }.map(\.element)
    }

    public static func detailPunition(_ p: PunitionFamille) -> String {
        let j = instant(p.donneeLe).map(jour) ?? p.donneeLe
        return ["Donnée le \(j)", p.etatLibelle].filter { !$0.isEmpty }.joined(separator: " · ")
    }

    public static func complementsPunition(_ p: PunitionFamille) -> [String] {
        var r: [String] = []
        let motif = p.motif.trimmingCharacters(in: .whitespacesAndNewlines)
        if !motif.isEmpty { r.append(motif) }
        if let d = instant(p.retenueDebut) {
            let lieu = (p.retenueLieu?.trimmingCharacters(in: .whitespaces)).flatMap { $0.isEmpty ? nil : ", \($0)" } ?? ""
            let fin = instant(p.retenueFin).map { " à \(heure($0))" } ?? ""
            r.append("Retenue le \(jour(d)) à \(heure(d))\(fin)\(lieu)")
        }
        if let t = p.travail?.trimmingCharacters(in: .whitespacesAndNewlines), !t.isEmpty {
            r.append("Travail à rendre : \(t)" + (p.echeance.map { " pour le \(date($0))" } ?? ""))
        }
        if let rep = p.reponse?.trimmingCharacters(in: .whitespacesAndNewlines), !rep.isEmpty { r.append("Réponse de l'établissement : \(rep)") }
        return r
    }

    /// Le serveur envoie un code : l'écran affiche les mots du site, et un code inconnu tel quel.
    public static func libelleQualite(_ code: String) -> String {
        switch code {
        case "eleve": return "Élève"
        case "representant_legal": return "Représentant légal"
        case "responsable_informe": return "Responsable informé"
        case "parent_information": return "Parent informé"
        default: return code
        }
    }

    public static func detailProcedure(_ p: ProcedureFamille) -> String {
        ["Procédure \(p.numero)".trimmingCharacters(in: .whitespaces), p.etat, libelleQualite(p.qualite)].filter { !$0.isEmpty }.joined(separator: " · ")
    }

    public static func complementsProcedure(_ p: ProcedureFamille) -> [String] {
        var r: [String] = []
        if let f = p.faitsReproches?.trimmingCharacters(in: .whitespacesAndNewlines), !f.isEmpty { r.append("Faits reprochés : \(f)") }
        if let d = p.finDelaiDefense { r.append("Observations possibles jusqu'au \(date(d))") }
        if let d = p.decisionPossibleLe { r.append("Décision possible à partir du \(date(d))") }
        if let s = p.sanction {
            let duree = s.dureeJours.map { " (\($0) jour\($0 > 1 ? "s" : ""))" } ?? ""
            r.append("Sanction : \(s.libelle)\(duree)")
            if let d = s.debut { r.append("Du \(date(d))" + (s.fin.map { " au \(date($0))" } ?? "")) }
            if let rc = s.recoursJusquAu { r.append("Recours possible jusqu'au \(date(rc))") }
        }
        return r
    }

    // ---- Observations de défense (DIS-165, DIS-175) ----

    public static let natureEcrite = "ecrite"
    public static let natureRendezVous = "rendez_vous_demande"
    public static let maxObservations = 8000
    public static let maxRendezVous = 300

    /// Les deux gestes que le serveur accepte d'une famille ou d'un élève (code, libellé affiché).
    public static let naturesDepot: [(code: String, libelle: String)] = [
        (natureEcrite, "Mes observations écrites"),
        (natureRendezVous, "Je demande à être reçu(e)"),
    ]

    public static let questionDeposer = "Envoyer ce message à l'établissement ? Il sera versé au dossier de la procédure, daté à l'envoi, et ne pourra être ni modifié ni retiré."
    public static let messageCoupureDepot = "La connexion a échoué : le message n'est peut-être pas déposé. Actualisez pour vérifier avant de recommencer."
    public static let rappelDelai = "L'établissement vérifie le délai au moment de l'envoi."

    public static func libelleNatureDepot(_ code: String) -> String { naturesDepot.first { $0.code == code }?.libelle ?? lisible(code) }

    public static func maxDepot(_ nature: String) -> Int { nature == natureRendezVous ? maxRendezVous : maxObservations }

    /// Message prêt à envoyer, ou `nil` (geste inconnu, texte vide ou trop long). Le serveur juge ensuite.
    public static func depotObservations(_ nature: String, _ texte: String) -> DepotObservationsBody? {
        guard naturesDepot.contains(where: { $0.code == nature }) else { return nil }
        let t = texte.trimmingCharacters(in: .whitespacesAndNewlines)
        return t.isEmpty || t.unicodeScalars.count > maxDepot(nature) ? nil : DepotObservationsBody(nature: nature, texte: t)
    }

    /// Délai affiché avant d'écrire et dans la confirmation ; `nil` si le serveur n'en donne pas.
    public static func delaiDefense(_ p: ProcedureFamille) -> String? {
        p.finDelaiDefense.map { "Vous pouvez déposer vos observations jusqu'au \(date($0)). \(rappelDelai)" }
    }

    public static func infoDepot(_ o: ObservationDeposee) -> String {
        let quand = instant(o.creeLe).map { " le \(jour($0)) à \(heure($0))" } ?? ""
        return "Votre message est déposé au dossier\(quand)."
    }

    public static func ligneObservation(_ o: ObservationDeposee) -> String {
        let quand = instant(o.creeLe).map { "\(jour($0)) à \(heure($0))" } ?? o.creeLe
        let t = o.texte?.trimmingCharacters(in: .whitespacesAndNewlines) ?? ""
        return "Déposé le \(quand) · \(libelleNatureDepot(o.nature))" + (t.isEmpty ? "" : " : \(t)")
    }

    public static func intentionDeposer(_ procedureId: String, _ b: DepotObservationsBody) -> String { "observations:\(procedureId):\(b.nature):\(b.texte.hashValue)" }

    public static func ordonnerSuivis(_ l: [SuiviFamille]) -> [SuiviFamille] {
        l.enumerated().sorted { a, b in
            if a.element.enCours != b.element.enCours { return a.element.enCours }
            if a.element.ouvertLe != b.element.ouvertLe { return a.element.ouvertLe > b.element.ouvertLe }
            return a.offset < b.offset
        }.map(\.element)
    }

    public static let maxContestation = 2000
    public static let contestationEnCours = "Contestation en cours : l'établissement doit répondre par écrit."
    public static let questionContester = "Envoyer cette contestation à la direction ? Elle sera enregistrée au dossier et ne pourra pas être modifiée."
    public static let messageCoupure = "La connexion a échoué : la contestation n'est peut-être pas envoyée. Actualisez avant de recommencer."

    public static func contestation(_ texte: String) -> ContesterBody? {
        let t = texte.trimmingCharacters(in: .whitespacesAndNewlines)
        return t.isEmpty || t.unicodeScalars.count > maxContestation ? nil : ContesterBody(texte: t)
    }

    public static func infoContestation(_ c: ContestationPunition) -> String { "Contestation envoyée. Réponse attendue avant le \(date(c.echeance))." }

    public static func intentionContester(_ punitionId: String, _ b: ContesterBody) -> String { "contester:\(punitionId):\(b.texte.hashValue)" }

    public static func detailSuivi(_ s: SuiviFamille) -> String {
        var parts = ["Ouvert le \(instant(s.ouvertLe).map(jour) ?? s.ouvertLe)", s.enCours ? "En cours" : "Terminé"]
        if let r = s.referentNom?.trimmingCharacters(in: .whitespaces), !r.isEmpty { parts.append("Référent : \(r)") }
        return parts.joined(separator: " · ")
    }

    public static func ligneEntree(_ e: EntreeSuiviFamille) -> String {
        let signe = e.signeRepresentantLe != nil ? " (signée)" : ""
        let t = e.texte.trimmingCharacters(in: .whitespacesAndNewlines)
        return "\(date(e.tenueLe)) · \(lisible(e.nature))\(signe)" + (t.isEmpty ? "" : " : \(t)")
    }
}

public extension ApiClient {
    func punitionsFamille(_ eleveId: String) async throws -> [PunitionFamille] { try await get("/eleves/\(seg(eleveId))/discipline/punitions-famille") }
    /// Élève : ses punitions et retenues quand l'établissement l'a autorisé (réglage) ; `nil` si le serveur refuse (réglage éteint).
    func mesPunitions(_ eleveId: String) async throws -> [PunitionFamille]? {
        do { return try await punitionsFamille(eleveId) } catch ErreurApi.interdit { return nil }
    }
    func proceduresFamille(_ eleveId: String) async throws -> [ProcedureFamille] { try await get("/eleves/\(seg(eleveId))/discipline/procedures-famille") }
    func suivisFamille(_ eleveId: String) async throws -> [SuiviFamille] { try await get("/discipline/famille/eleves/\(seg(eleveId))/suivis") }
}

public extension ApiClient {
    /// Dépose des observations (ou une demande de rendez-vous) : 201 avec la ligne versée ; le serveur refuse hors délai ou sans le droit.
    func deposerObservations(_ procedureId: String, _ corps: DepotObservationsBody, cle: String? = nil) async throws -> ObservationDeposee {
        let data = try await envoyer("POST", "/discipline/procedures/\(seg(procedureId))/observations", corps: try Self.encodeur.encode(corps), cle: cle)
        return try decoder(data)
    }

    func contesterPunition(_ punitionId: String, _ corps: ContesterBody, cle: String? = nil) async throws -> ContestationPunition {
        let data = try await envoyer("POST", "/discipline/punitions/\(seg(punitionId))/contester", corps: try Self.encodeur.encode(corps), cle: cle)
        return try decoder(data)
    }
}

/// Ma discipline (élève) : le serveur ne sert au compte élève que les procédures dont il est destinataire ; punitions,
/// retenues et faits lui sont refusés (réservés aux représentants légaux).
public enum MaDiscipline {
    public static let perimetre = "Vous voyez ici les procédures disciplinaires qui vous sont adressées, et vous pouvez y déposer vos observations. Si votre établissement l'a autorisé, vous voyez aussi vos propres punitions et retenues. Les faits signalés restent réservés aux représentants légaux."
    public static let punitionsVide = "Aucune punition ni retenue."
    public static let vide = "Aucune procédure disciplinaire ne vous est adressée."
}

extension Module {
    public static let maDiscipline = Module(id: "ma_discipline", titre: "Ma discipline", ordre: 128, symbole: "checkmark.shield")

    /// Vie scolaire de l'enfant (socle 20) : punitions, procédures, suivis ; lecture, pour la famille.
    public static let disciplineFamille = Module(id: "discipline_famille", titre: "Vie scolaire de l'enfant", ordre: 204, symbole: "checkmark.shield")
}

extension DeclarationModule {
    public static let maDiscipline = DeclarationModule(.maDiscipline) { $0.profil == .eleve }
    public static let disciplineFamille = DeclarationModule(.disciplineFamille) { $0.profil == .famille }
}
