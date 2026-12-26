import Foundation

// MARK: Comptabilité (socle 48, lot CG6b) : notes de frais, photographier le ticket depuis le mobile (CG-M1)
// Miroir de `NotesFrais.kt`. Un agent photographie son ticket, saisit une dépense, soumet sa note et suit son état ; un valideur
// (`achats.valider`, direction) ouvre le justificatif, valide, refuse ou renvoie. Une note porte une ou plusieurs lignes (dépenses et
// trajets au barème kilométrique) ; une pièce se joint à une dépense d'une note encore ouverte. Le serveur juge tout (droits, séparation
// des tâches, plafonds, antivirus du fichier, barème et cumul de kilomètres : l'estimation affichée à la saisie n'engage rien). La
// comptabilisation et le règlement restent sur le web. Montants en centimes entiers. Lecture directe, aucune copie hors ligne.

public struct NoteFrais: Codable, Equatable, Identifiable, Sendable {
    public let id: String
    public let numero: String
    public let objet: String
    /// `brouillon`, `soumise`, `a_completer`, `validee`, `refusee`, `comptabilisee`, `payee` ou `annulee`.
    public let etat: String
    public let totalTtcCentimes: Int64
    public let nbLignes: Int
    public let etapeAttendue: String?
    public let motifDecision: String?

    public init(id: String, numero: String, objet: String, etat: String, totalTtcCentimes: Int64 = 0, nbLignes: Int = 0, etapeAttendue: String? = nil, motifDecision: String? = nil) {
        self.id = id; self.numero = numero; self.objet = objet; self.etat = etat; self.totalTtcCentimes = totalTtcCentimes
        self.nbLignes = nbLignes; self.etapeAttendue = etapeAttendue; self.motifDecision = motifDecision
    }
}

public struct LigneNoteFrais: Codable, Equatable, Identifiable, Sendable {
    public let id: String
    public let dateDepense: String
    public let nature: String
    public let libelle: String
    public let montantTtcCentimes: Int64
    public let tvaBp: Int?
    public let compteNumero: String?
    public let trajet: String?
    public let distanceKm: Int?
    public let cvFiscaux: Int?
    public let justificatifObjetId: String?

    public init(id: String, dateDepense: String, nature: String, libelle: String, montantTtcCentimes: Int64 = 0, justificatifObjetId: String? = nil,
                tvaBp: Int? = nil, compteNumero: String? = nil, trajet: String? = nil, distanceKm: Int? = nil, cvFiscaux: Int? = nil) {
        self.id = id; self.dateDepense = dateDepense; self.nature = nature; self.libelle = libelle
        self.montantTtcCentimes = montantTtcCentimes; self.justificatifObjetId = justificatifObjetId
        self.tvaBp = tvaBp; self.compteNumero = compteNumero; self.trajet = trajet; self.distanceKm = distanceKm; self.cvFiscaux = cvFiscaux
    }
}

public struct DecisionNoteFrais: Codable, Equatable, Sendable {
    public let etape: String
    public let decision: String
    public let motif: String?
}

public struct NoteFraisDetail: Codable, Equatable, Sendable {
    public let note: NoteFrais
    public let lignes: [LigneNoteFrais]
    public let decisions: [DecisionNoteFrais]
    public let alertes: [String]
}

/// Ligne envoyée : une dépense (montant TTC et TVA) ou un trajet `kilometrique` (trajet, distance, puissance fiscale : le montant est
/// ignoré par le serveur, le barème décide).
public struct LigneNoteFraisBody: Codable, Equatable, Sendable {
    public let dateDepense: String
    public let nature: String
    public let libelle: String
    public let montantTtcCentimes: Int64?
    public let tvaBp: Int?
    public let compteNumero: String?
    public let trajet: String?
    public let distanceKm: Int?
    public let cvFiscaux: Int?
    public let justificatifObjetId: String?

    public init(dateDepense: String, nature: String, libelle: String, montantTtcCentimes: Int64? = nil, tvaBp: Int? = nil, compteNumero: String? = nil,
                trajet: String? = nil, distanceKm: Int? = nil, cvFiscaux: Int? = nil, justificatifObjetId: String? = nil) {
        self.dateDepense = dateDepense; self.nature = nature; self.libelle = libelle
        self.montantTtcCentimes = montantTtcCentimes; self.tvaBp = tvaBp; self.compteNumero = compteNumero
        self.trajet = trajet; self.distanceKm = distanceKm; self.cvFiscaux = cvFiscaux; self.justificatifObjetId = justificatifObjetId
    }

    /// Même ligne avec le justificatif `objet` posé dessus.
    public func avecJustificatif(_ objet: String) -> LigneNoteFraisBody {
        LigneNoteFraisBody(dateDepense: dateDepense, nature: nature, libelle: libelle, montantTtcCentimes: montantTtcCentimes, tvaBp: tvaBp,
                           compteNumero: compteNumero, trajet: trajet, distanceKm: distanceKm, cvFiscaux: cvFiscaux, justificatifObjetId: objet)
    }
}

public struct CreerNoteFraisBody: Codable, Equatable, Sendable {
    public let objet: String
    public let lignes: [LigneNoteFraisBody]

    public init(objet: String, lignes: [LigneNoteFraisBody]) { self.objet = objet; self.lignes = lignes }
}

/// `PUT /comptabilite/notes-frais/{id}` : `lignes` présent remplace toutes les lignes (brouillon ou « à compléter », son agent).
struct ModifierNoteFraisBody: Codable { let objet: String?; let lignes: [LigneNoteFraisBody]? }

/// Indemnité d'un trajet au barème, cumul de l'agent sur l'année compris (`GET .../bareme/estimer`) : information, rien n'est engagé.
public struct EstimationKm: Codable, Equatable, Sendable {
    public let annee: Int
    public let distanceKm: Int
    public let cvFiscaux: Int
    public let cumulAvantKm: Int
    public let indemniteCentimes: Int64
}

struct DeposerJustificatifBody: Codable { let nom: String; let contenuBase64: String }
struct DecisionNoteFraisBody: Codable { let motif: String? }

public struct JustificatifDepose: Codable, Equatable, Sendable {
    public let objetId: String
    public let nom: String
    public let mime: String
    public let tailleOctets: Int64
}

public struct LienJustificatif: Codable, Equatable, Sendable {
    public let url: String
    public let expiresAt: Int64
}

public extension Module {
    static let notesFrais = Module(id: "notesFrais", titre: "Notes de frais", ordre: 157, symbole: "receipt")
}

public enum NotesFrais {
    /// Agent (dépose) ou valideur (`achats.valider`, direction) : le serveur juge chaque geste.
    public static let declaration = DeclarationModule(.notesFrais) { c in
        c.profil == .personnel && (c.a("achats.demander") || c.a("achats.valider") || c.a("budget.voter"))
    }

    public static let prefixeChemins = "/comptabilite/notes-frais"
    public static let maxTexte = 500
    public static let maxLibelle = 200
    /// Le serveur refuse au-delà de 10 Mio (politique de fichiers) : on garde de la marge.
    public static let maxOctets = 8 * 1024 * 1024
    public static let coteMaxPhoto = 2000
    /// Nature d'un trajet au barème kilométrique.
    public static let natureKm = "kilometrique"
    public static let maxLignes = 100
    public static let maxKm = 5000
    public static let maxCv = 50

    /// Natures de dépense connues du serveur (le trajet kilométrique a sa propre saisie : `natureKm`).
    public static let natures: [(code: String, libelle: String)] = [
        ("repas", "Repas"), ("transport", "Transport"), ("hebergement", "Hébergement"),
        ("peage_parking", "Péage, parking"), ("fournitures", "Fournitures"), ("autre", "Autre"),
    ]

    /// `12,5` ou `12.50` → 1250 centimes ; `nil` si illisible, nul, négatif ou à plus de deux décimales.
    public static func centimes(_ saisie: String) -> Int64? {
        let t = saisie.trimmingCharacters(in: .whitespaces).replacingOccurrences(of: ",", with: ".").replacingOccurrences(of: " ", with: "")
        guard t.range(of: #"^\d{1,9}(\.\d{1,2})?$"#, options: .regularExpression) != nil else { return nil }
        let p = t.split(separator: ".", omittingEmptySubsequences: false)
        let entier = Int64(p[0]) ?? 0
        var dec = p.count > 1 ? String(p[1]) : ""
        while dec.count < 2 { dec += "0" }
        let v = entier * 100 + (Int64(dec) ?? 0)
        return v > 0 ? v : nil
    }

    /// `1250` → « 12,50 € ».
    public static func euros(_ centimes: Int64) -> String {
        let a = centimes < 0 ? -centimes : centimes
        return (centimes < 0 ? "-" : "") + "\(a / 100),\(String(format: "%02d", Int(a % 100))) €"
    }

    /// Taux de TVA saisi en pour cent (`20`, `5,5`) → points de base ; `nil` si illisible. Vide : 0.
    public static func tvaBp(_ saisie: String) -> Int? {
        let t = saisie.trimmingCharacters(in: .whitespaces).replacingOccurrences(of: ",", with: ".")
        if t.isEmpty { return 0 }
        guard t.range(of: #"^\d{1,2}(\.\d{1,2})?$"#, options: .regularExpression) != nil else { return nil }
        let p = t.split(separator: ".", omittingEmptySubsequences: false)
        var dec = p.count > 1 ? String(p[1]) : ""
        while dec.count < 2 { dec += "0" }
        let v = (Int(p[0]) ?? 0) * 100 + (Int(dec) ?? 0)
        return v <= 10_000 ? v : nil
    }

    public static func libelleEtat(_ e: String) -> String {
        switch e {
        case "brouillon": return "Brouillon"
        case "soumise": return "En attente de validation"
        case "a_completer": return "À compléter"
        case "validee": return "Validée"
        case "refusee": return "Refusée"
        case "comptabilisee": return "Comptabilisée"
        case "payee": return "Remboursée"
        case "annulee": return "Annulée"
        default: return e
        }
    }

    public static func libelleNature(_ n: String) -> String {
        if let x = natures.first(where: { $0.code == n }) { return x.libelle }
        return n == natureKm ? "Trajet" : n
    }

    public static func jour(_ iso: String) -> String {
        iso.count >= 10 ? "\(iso.dropFirst(8).prefix(2))/\(iso.dropFirst(5).prefix(2))/\(iso.prefix(4))" : iso
    }

    public static func titre(_ n: NoteFrais) -> String { "\(n.numero) · \(n.objet)" }

    public static func detail(_ n: NoteFrais) -> String {
        var s = "\(libelleEtat(n.etat)) · \(euros(n.totalTtcCentimes)) TTC"
        if n.etat == "soumise", n.etapeAttendue == "direction" { s += " · chez la direction" }
        return s
    }

    public static func ligne(_ l: LigneNoteFrais) -> String {
        let km = l.nature == natureKm
        var base = "\(jour(l.dateDepense)) · \(libelleNature(l.nature)) · \(l.libelle)"
        if km, let d = l.distanceKm { base += " · \(l.trajet ?? "trajet"), \(d) km, \(l.cvFiscaux.map(String.init) ?? "?") CV" }
        // Un trajet n'a pas de ticket : le barème le justifie.
        return base + " · \(euros(l.montantTtcCentimes))" + (km ? "" : (l.justificatifObjetId != nil ? " · justificatif joint" : " · justificatif manquant"))
    }

    private static func rang(_ e: String) -> Int {
        switch e {
        case "a_completer": return 0
        case "brouillon": return 1
        case "soumise": return 2
        default: return 3
        }
    }

    /// À agir d'abord : à compléter, brouillons, puis le reste dans l'ordre du serveur (le plus récent d'abord).
    public static func ordonner(_ l: [NoteFrais]) -> [NoteFrais] {
        l.enumerated().sorted { a, b in
            let (ra, rb) = (rang(a.element.etat), rang(b.element.etat))
            return ra != rb ? ra < rb : a.offset < b.offset
        }.map(\.element)
    }

    public static func soumettable(_ n: NoteFrais) -> Bool { n.etat == "brouillon" || n.etat == "a_completer" }
    public static func annulable(_ n: NoteFrais) -> Bool { ["brouillon", "a_completer", "soumise"].contains(n.etat) }
    public static func decidable(_ n: NoteFrais) -> Bool { n.etat == "soumise" }

    /// Tous les justificatifs sont joints : sinon le serveur refuse la soumission (on le dit avant).
    public static func justificatifsComplets(_ d: NoteFraisDetail) -> Bool {
        d.lignes.allSatisfy { $0.nature == natureKm || $0.justificatifObjetId != nil }
    }

    public static func motifRecevable(_ m: String) -> Bool {
        let t = m.trimmingCharacters(in: .whitespacesAndNewlines)
        return !t.isEmpty && t.count <= maxTexte
    }

    /// Note d'une dépense. `nil` si la saisie est incohérente : le bouton reste alors inactif. Le justificatif (identifiant rendu par le
    /// serveur au dépôt de la photo) est obligatoire ici : une dépense sans ticket ne se soumettrait pas.
    public static func corps(objet: String, date: String, nature: String, libelle: String, montantTtc: String, tva: String, justificatifId: String?, aujourdhui: String) -> CreerNoteFraisBody? {
        guard let l = ligneDepense(date: date, nature: nature, libelle: libelle, montantTtc: montantTtc, tva: tva, justificatifId: justificatifId, aujourdhui: aujourdhui) else { return nil }
        return note(objet: objet, lignes: [l])
    }

    private static func dateRecevable(_ date: String, _ aujourdhui: String) -> Bool {
        date.range(of: #"^\d{4}-\d{2}-\d{2}$"#, options: .regularExpression) != nil && date <= aujourdhui
    }

    /// Une dépense saisie → ligne à envoyer, ou `nil` si la saisie est incohérente (le bouton « Ajouter » reste inactif).
    public static func ligneDepense(date: String, nature: String, libelle: String, montantTtc: String, tva: String, justificatifId: String?, aujourdhui: String) -> LigneNoteFraisBody? {
        let l = libelle.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !l.isEmpty, l.count <= maxLibelle, let m = centimes(montantTtc), let t = tvaBp(tva), natures.contains(where: { $0.code == nature }),
              dateRecevable(date, aujourdhui), let j = justificatifId, !j.isEmpty else { return nil }
        return LigneNoteFraisBody(dateDepense: date, nature: nature, libelle: l, montantTtcCentimes: m, tvaBp: t, justificatifObjetId: j)
    }

    private static func entierBorne(_ saisie: String, _ min: Int, _ max: Int) -> Int? {
        let t = saisie.trimmingCharacters(in: .whitespaces)
        guard t.range(of: #"^\d{1,5}$"#, options: .regularExpression) != nil, let v = Int(t), v >= min, v <= max else { return nil }
        return v
    }

    /// Un trajet saisi → ligne à envoyer. Distance de 1 à 5000 km, puissance fiscale de 1 à 50 CV ; le barème calcule l'indemnité.
    public static func ligneTrajet(date: String, libelle: String, trajet: String, distanceKm: String, cvFiscaux: String, aujourdhui: String) -> LigneNoteFraisBody? {
        let l = libelle.trimmingCharacters(in: .whitespacesAndNewlines)
        let t = trajet.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !l.isEmpty, l.count <= maxLibelle, !t.isEmpty, t.count <= maxLibelle,
              let d = entierBorne(distanceKm, 1, maxKm), let cv = entierBorne(cvFiscaux, 1, maxCv), dateRecevable(date, aujourdhui) else { return nil }
        return LigneNoteFraisBody(dateDepense: date, nature: natureKm, libelle: l, trajet: t, distanceKm: d, cvFiscaux: cv)
    }

    /// Note de une ou plusieurs lignes (dépenses et trajets mêlés).
    public static func note(objet: String, lignes: [LigneNoteFraisBody]) -> CreerNoteFraisBody? {
        let o = objet.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !o.isEmpty, o.count <= maxLibelle, !lignes.isEmpty, lignes.count <= maxLignes else { return nil }
        return CreerNoteFraisBody(objet: o, lignes: lignes)
    }

    /// Résumé d'une ligne en attente d'envoi (avant confirmation).
    public static func resume(_ l: LigneNoteFraisBody) -> String {
        if l.nature == natureKm {
            return "\(jour(l.dateDepense)) · Trajet · \(l.libelle) · \(l.distanceKm ?? 0) km, \(l.cvFiscaux ?? 0) CV (indemnité calculée par le barème)"
        }
        return "\(jour(l.dateDepense)) · \(libelleNature(l.nature)) · \(l.libelle) · \(euros(l.montantTtcCentimes ?? 0))"
    }

    /// Montant TTC des dépenses en attente (hors trajets, que le barème chiffre).
    public static func totalDepenses(_ lignes: [LigneNoteFraisBody]) -> Int64 {
        lignes.filter { $0.nature != natureKm }.reduce(0) { $0 + ($1.montantTtcCentimes ?? 0) }
    }

    /// Lignes d'une note existante renvoyées telles quelles : `PUT` remplace toutes les lignes. Un trajet repart sans montant (le barème
    /// le recalcule, cumul compris) ; une dépense garde son montant et sa TVA ; toutes gardent leur compte et leur pièce.
    public static func lignesEnCorps(_ lignes: [LigneNoteFrais]) -> [LigneNoteFraisBody] {
        lignes.map { l in
            if l.nature == natureKm {
                return LigneNoteFraisBody(dateDepense: l.dateDepense, nature: l.nature, libelle: l.libelle, compteNumero: l.compteNumero, trajet: l.trajet, distanceKm: l.distanceKm, cvFiscaux: l.cvFiscaux, justificatifObjetId: l.justificatifObjetId)
            }
            return LigneNoteFraisBody(dateDepense: l.dateDepense, nature: l.nature, libelle: l.libelle, montantTtcCentimes: l.montantTtcCentimes, tvaBp: l.tvaBp,
                                      compteNumero: l.compteNumero, justificatifObjetId: l.justificatifObjetId)
        }
    }

    /// Note ouverte : une dépense ou un trajet s'y ajoute, une pièce s'y joint (son agent, brouillon ou « à compléter »).
    public static func modifiable(_ n: NoteFrais) -> Bool { soumettable(n) }

    /// Une pièce se joint à une dépense (pas à un trajet) encore sans justificatif.
    public static func piecePossible(_ n: NoteFrais, _ l: LigneNoteFrais) -> Bool { modifiable(n) && l.nature != natureKm && l.justificatifObjetId == nil }

    /// Lignes de la note avec le justificatif `objetId` posé sur la ligne `ligneId` ; les autres lignes ne changent pas.
    public static func avecPiece(_ lignes: [LigneNoteFrais], ligneId: String, objetId: String) -> [LigneNoteFraisBody] {
        zip(lignes, lignesEnCorps(lignes)).map { $0.id == ligneId ? $1.avecJustificatif(objetId) : $1 }
    }

    /// Lignes de la note suivies de la ligne neuve (ajout d'une dépense ou d'un trajet à une note ouverte).
    public static func avecLigne(_ lignes: [LigneNoteFrais], _ neuve: LigneNoteFraisBody) -> [LigneNoteFraisBody]? {
        let l = lignesEnCorps(lignes) + [neuve]
        return l.count <= maxLignes ? l : nil
    }

    /// Nom de fichier propre à l'envoi (aucun chemin).
    public static func nomJustificatif(horodatage: String, extension ext: String) -> String {
        let e = ext.lowercased().filter { $0.isLetter || $0.isNumber }
        return "ticket-\(horodatage).\(e.isEmpty ? "jpg" : e)"
    }

    public static func envoyable(octets: Int) -> Bool { octets >= 1 && octets <= maxOctets }

    /// Dimensions après réduction : le grand côté ne dépasse pas `coteMaxPhoto` ; jamais d'agrandissement.
    public static func dimensionsReduites(largeur: Int, hauteur: Int) -> (Int, Int) {
        let grand = max(largeur, hauteur)
        if grand <= coteMaxPhoto || largeur <= 0 || hauteur <= 0 { return (largeur, hauteur) }
        let f = Double(coteMaxPhoto) / Double(grand)
        return (max(1, Int((Double(largeur) * f).rounded())), max(1, Int((Double(hauteur) * f).rounded())))
    }

    /// Adresse à ouvrir : le serveur peut rendre un chemin relatif à l'hôte de l'appli.
    public static func adresseAbsolue(base: String, url: String) -> String {
        if url.hasPrefix("http://") || url.hasPrefix("https://") { return url }
        let b = base.hasSuffix("/") ? String(base.dropLast()) : base
        let u = url.hasPrefix("/") ? String(url.dropFirst()) : url
        return b + "/" + u
    }

    public static func questionSoumettre(_ n: NoteFrais) -> String { "Soumettre la note \(n.numero) (\(euros(n.totalTtcCentimes)) TTC) à validation ?" }
    public static func questionAnnuler(_ n: NoteFrais) -> String { "Annuler la note \(n.numero) ?" }
    public static func questionValider(_ n: NoteFrais) -> String { "Valider la note \(n.numero) (\(euros(n.totalTtcCentimes)) TTC) ?" }
    public static func questionRefuser(_ n: NoteFrais) -> String { "Refuser la note \(n.numero) ? L'agent est prévenu avec votre motif." }
    public static func questionRenvoyer(_ n: NoteFrais) -> String { "Renvoyer la note \(n.numero) à l'agent pour la compléter ?" }

    public static let messageCoupure = "La connexion a échoué : le geste n'est peut-être pas enregistré. Actualisez la liste avant de recommencer."
    public static let messagePhotoIllisible = "Cette photo n'a pas pu être lue. Reprenez-la ou choisissez un autre fichier."
    public static let messageTropLourd = "Ce fichier est trop lourd. Reprenez la photo ou choisissez un fichier plus léger."

    public static func intention(_ geste: String, _ id: String, motif: String? = nil) -> String { "ndf-\(geste):\(id):\(motif ?? "")" }
    public static func intentionCreer(_ b: CreerNoteFraisBody) -> String {
        "ndf-creer:\(b.objet):" + b.lignes.map { signature($0) }.joined(separator: ",")
    }
    public static func intentionModifier(_ id: String, _ lignes: [LigneNoteFraisBody]) -> String { "ndf-modifier:\(id):" + lignes.map { signature($0) }.joined(separator: ",") }
    /// Toute la ligne fait partie de l'intention : corriger une date ou une TVA après une coupure est un autre envoi (autre clé).
    private static func signature(_ l: LigneNoteFraisBody) -> String { String(describing: l) }
    public static func intentionDeposer(_ nom: String, _ taille: Int) -> String { "ndf-justificatif:\(nom):\(taille)" }
}

public extension ApiClient {
    func notesFrais(portee: String) async throws -> [NoteFrais] { try await get("/comptabilite/notes-frais?portee=\(q(portee))") }

    func noteFrais(_ id: String) async throws -> NoteFraisDetail { try await get("/comptabilite/notes-frais/\(seg(id))") }

    func deposerJustificatif(nom: String, octets: Data, cle: String? = nil) async throws -> JustificatifDepose {
        let corps = try Self.encodeur.encode(DeposerJustificatifBody(nom: nom, contenuBase64: octets.base64EncodedString()))
        return try decoder(try await envoyer("POST", "/comptabilite/notes-frais/justificatifs", corps: corps, cle: cle))
    }

    func creerNoteFrais(_ corps: CreerNoteFraisBody, cle: String? = nil) async throws -> NoteFraisDetail {
        try decoder(try await envoyer("POST", "/comptabilite/notes-frais", corps: try Self.encodeur.encode(corps), cle: cle))
    }

    func modifierNoteFrais(_ id: String, lignes: [LigneNoteFraisBody], cle: String? = nil) async throws -> NoteFraisDetail {
        let corps = try Self.encodeur.encode(ModifierNoteFraisBody(objet: nil, lignes: lignes))
        return try decoder(try await envoyer("PUT", "/comptabilite/notes-frais/\(seg(id))", corps: corps, cle: cle))
    }

    /// Indemnité d'un trajet au barème de l'année de `date`, cumul de l'agent compris.
    func estimerKm(date: String, distanceKm: Int, cvFiscaux: Int) async throws -> EstimationKm {
        try await get("/comptabilite/notes-frais/bareme/estimer?date=\(q(date))&distance_km=\(distanceKm)&cv_fiscaux=\(cvFiscaux)")
    }

    func soumettreNoteFrais(_ id: String, cle: String? = nil) async throws -> NoteFraisDetail {
        try decoder(try await envoyer("POST", "/comptabilite/notes-frais/\(seg(id))/soumettre", corps: Data("{}".utf8), cle: cle))
    }

    func validerNoteFrais(_ id: String, cle: String? = nil) async throws -> NoteFraisDetail {
        try decoder(try await envoyer("POST", "/comptabilite/notes-frais/\(seg(id))/valider", corps: Data("{}".utf8), cle: cle))
    }

    private func deciderNote(_ id: String, _ geste: String, _ motif: String, _ cle: String?) async throws -> NoteFraisDetail {
        let m = motif.trimmingCharacters(in: .whitespacesAndNewlines)
        let corps = try Self.encodeur.encode(DecisionNoteFraisBody(motif: m.isEmpty ? nil : m))
        return try decoder(try await envoyer("POST", "/comptabilite/notes-frais/\(seg(id))/\(geste)", corps: corps, cle: cle))
    }

    func refuserNoteFrais(_ id: String, motif: String, cle: String? = nil) async throws -> NoteFraisDetail { try await deciderNote(id, "refuser", motif, cle) }
    func renvoyerNoteFrais(_ id: String, motif: String, cle: String? = nil) async throws -> NoteFraisDetail { try await deciderNote(id, "renvoyer", motif, cle) }
    func annulerNoteFrais(_ id: String, motif: String, cle: String? = nil) async throws -> NoteFraisDetail { try await deciderNote(id, "annuler", motif, cle) }

    func lienJustificatif(note: String, ligne: String) async throws -> LienJustificatif {
        try await get("/comptabilite/notes-frais/\(seg(note))/lignes/\(seg(ligne))/justificatif/lien")
    }
}
