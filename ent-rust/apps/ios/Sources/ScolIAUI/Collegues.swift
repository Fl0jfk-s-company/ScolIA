#if os(iOS)
import PDFKit
import PhotosUI
import ScolIACore
import SwiftUI
import UIKit
import UniformTypeIdentifiers

/// Écran du module (registre).
let ecranCollegues = EcranDeclare(.collegues) { EcranCollegues(modele: $0.modele, moi: $0.me.userId, monRole: $0.me.role, peutAppeler: $0.espace.appelle) }

private func direct<T>(_ v: T) -> Lecture<T> { Lecture(valeur: v, horsLigne: false, horodatage: Date()) }

/// Exécute un geste et traduit les erreurs ; `false` : il n'a pas abouti (le message est passé à `surErreur`).
@MainActor
@discardableResult
private func geste(_ modele: AppModele, _ surErreur: (String) -> Void, _ bloc: () async throws -> Void) async -> Bool {
    do {
        try await bloc()
        return true
    } catch ErreurApi.nonAuthentifie {
        modele.sessionPerdue()
    } catch ErreurApi.appliTropAncienne(let m) {
        modele.miseAJourRequise = m
    } catch ErreurApi.horsLigne {
        surErreur(Collegues.messageCoupure)
    } catch is CancellationError {
    } catch {
        surErreur(error.localizedDescription)
    }
    return false
}

private enum FeuilleCollegues: Int, Identifiable {
    case directe, salon
    var id: Int { rawValue }
}

/// Messagerie entre collègues (personnel seulement), miroir de `Collegues.kt` : conversations et salons, fil avec réponses,
/// corrections, retraits et pièces jointes, avis et membres. Le serveur juge chaque geste ; rien n'est gardé hors ligne.
struct EcranCollegues: View {
    let modele: AppModele
    let moi: String
    let monRole: String
    var peutAppeler = false
    @State private var version = 0
    @State private var feuille: FeuilleCollegues?
    @State private var ouverte: ColConversation?

    var body: some View {
        List {
            Section {
                Button("Nouvelle conversation") { feuille = .directe }
                Button("Nouveau salon") { feuille = .salon }
            }
            Section {
                Chargeur(modele: modele, cle: "col-liste#\(version)", charger: { direct(try await modele.client!.colConversations()) }) { liste, recharger in
                    if liste.isEmpty { Text("Aucune conversation.") }
                    ForEach(liste) { c in
                        Button { ouverte = c } label: {
                            Ligne(titre: c.nom, detail: Collegues.detailConversation(c), droite: Collegues.libelleNonLus(c.nonLus))
                                .accessibilityElement(children: .combine)
                        }
                        .buttonStyle(.plain)
                    }
                    Button("Actualiser") { recharger() }
                }
            }
        }
        .navigationTitle("Collègues")
        .masqueSiCapture()
        .navigationDestination(item: $ouverte) { c in
            FilCollegues(modele: modele, moi: moi, conversation: c, peutAppeler: peutAppeler) { ouverte = nil }
                .onDisappear { version += 1 }
        }
        .sheet(item: $feuille) { f in
            NavigationStack {
                switch f {
                case .directe: NouvelleDirecte(modele: modele) { c in feuille = nil; ouverte = c }
                case .salon: NouveauSalonCollegues(modele: modele, monRole: monRole) { c in feuille = nil; ouverte = c }
                }
            }
            .masqueSiCapture()
        }
    }
}

private struct NouvelleDirecte: View {
    let modele: AppModele
    let ouvrir: (ColConversation) -> Void
    @State private var saisie = ""
    @State private var terme = ""
    @State private var envoi = false
    @State private var erreur: String?

    var body: some View {
        List {
            Section {
                TextField("Nom d'un collègue", text: $saisie).autocorrectionDisabled().onSubmit { terme = saisie }
                Button("Chercher") { terme = saisie }
                if let e = erreur { MessageErreur(texte: e) }
            }
            Chargeur(modele: modele, cle: "col-annuaire#\(terme)", charger: { direct(try await modele.client!.colAnnuaire(terme)) }) { liste, _ in
                if liste.isEmpty { Text("Aucun collègue trouvé.") }
                ForEach(liste) { p in
                    Button(p.nom) { Task { await choisir(p) } }.disabled(envoi)
                }
            }
        }
        .navigationTitle("Nouvelle conversation")
        .navigationBarTitleDisplayMode(.inline)
    }

    @MainActor
    private func choisir(_ p: ColCollegue) async {
        envoi = true
        erreur = nil
        await geste(modele, { erreur = $0 }) {
            let c = try await modele.cles.executer("collegues-directe:\(p.userId)") { (k: String) in try await modele.client!.colOuvrirDirecte(p.userId, cle: k) }
            ouvrir(c)
        }
        envoi = false
    }
}

private struct NouveauSalonCollegues: View {
    let modele: AppModele
    let monRole: String
    let ouvrir: (ColConversation) -> Void
    @State private var nom = ""
    @State private var description = ""
    @State private var visibilite = "prive"
    @State private var membres: [String: String] = [:]
    @State private var saisie = ""
    @State private var terme = ""
    @State private var tente = false
    @State private var envoi = false
    @State private var erreur: String?

    var body: some View {
        Form {
            Section {
                TextField("Nom du salon", text: $nom)
                TextField("Description (facultative)", text: $description)
                Picker("Accès", selection: $visibilite) {
                    ForEach(["prive", "tous", "role"], id: \.self) { Text(Collegues.libelleVisibilite($0)).tag($0) }
                }
            }
            Section("Membres (\(membres.count))") {
                TextField("Nom d'un collègue", text: $saisie).autocorrectionDisabled().onSubmit { terme = saisie }
                Button("Chercher") { terme = saisie }
                Chargeur(modele: modele, cle: "col-membres#\(terme)", charger: { direct(try await modele.client!.colAnnuaire(terme)) }) { liste, _ in
                    ForEach(liste) { p in
                        Button {
                            if membres[p.userId] == nil { membres[p.userId] = p.nom } else { membres[p.userId] = nil }
                        } label: {
                            HStack {
                                Text(p.nom)
                                Spacer()
                                if membres[p.userId] != nil { Image(systemName: "checkmark").accessibilityHidden(true) }
                            }
                        }
                        .buttonStyle(.plain)
                        .accessibilityAddTraits(membres[p.userId] != nil ? .isSelected : [])
                    }
                }
            }
            Section {
                if tente, let e = Collegues.erreurSalon(nom: nom, description: description) { Text(e).foregroundStyle(.red) }
                if let e = erreur { MessageErreur(texte: e) }
                Button("Créer le salon") { Task { await creer() } }.disabled(envoi)
            }
        }
        .navigationTitle("Nouveau salon")
        .navigationBarTitleDisplayMode(.inline)
    }

    @MainActor
    private func creer() async {
        tente = true
        guard Collegues.erreurSalon(nom: nom, description: description) == nil else { return }
        envoi = true
        erreur = nil
        let corps = Collegues.corpsSalon(nom: nom, description: description, visibilite: visibilite, monRole: monRole, membres: Array(membres.keys))
        let intention = "collegues-salon:\(corps.nom)\u{1F}\(corps.description)\u{1F}\(corps.visibilite)\u{1F}\(corps.membres.joined(separator: ","))"
        await geste(modele, { erreur = $0 }) {
            let c = try await modele.cles.executer(intention) { (k: String) in try await modele.client!.colCreerSalon(corps, cle: k) }
            ouvrir(c)
        }
        envoi = false
    }
}

/// Pièce choisie, en mémoire jusqu'à l'envoi ; jamais écrite sur disque.
private struct PieceChoisie {
    let nom: String
    let mime: String
    let octets: Data
}

/// Une photo est redessinée (orientation appliquée, métadonnées dont la position GPS retirées), réduite à 2000 pixels de
/// grand côté et recompressée en JPEG.
private func photoPreparee(_ donnees: Data, nom: String) -> PieceChoisie? {
    guard let image = UIImage(data: donnees) else { return nil }
    let largeur = image.size.width * image.scale
    let hauteur = image.size.height * image.scale
    guard largeur > 0, hauteur > 0 else { return nil }
    let ratio = min(1, 2000 / max(largeur, hauteur))
    let taille = CGSize(width: (largeur * ratio).rounded(), height: (hauteur * ratio).rounded())
    let format = UIGraphicsImageRendererFormat.default()
    format.scale = 1
    let rendu = UIGraphicsImageRenderer(size: taille, format: format).image { _ in image.draw(in: CGRect(origin: .zero, size: taille)) }
    guard let jpeg = rendu.jpegData(compressionQuality: 0.82), jpeg.count <= Collegues.pieceMaxOctets else { return nil }
    return PieceChoisie(nom: nom, mime: "image/jpeg", octets: jpeg)
}

private let typesDocuments: [UTType] = [.pdf, .png, .jpeg, .gif, .webP, .plainText]
    + ["docx", "xlsx", "pptx", "odt", "ods", "odp"].compactMap { UTType(filenameExtension: $0) }

private struct FilCollegues: View {
    let modele: AppModele
    let moi: String
    let conversation: ColConversation
    let peutAppeler: Bool
    let quitte: () -> Void
    @Environment(\.scenePhase) private var phase
    @State private var messages: [ColMessage]?
    @State private var encoreAvant = false
    @State private var dernierLu: String?
    @State private var releve = 0
    @State private var erreurLecture: String?
    @State private var erreur: String?
    @State private var texte = ""
    @State private var reponseA: ColMessage?
    @State private var correction: ColMessage?
    @State private var piece: PieceChoisie?
    /// Message déjà envoyé dont la pièce reste à joindre.
    @State private var sansPiece: String?
    @State private var confirmer = false
    @State private var aRetirer: ColMessage?
    @State private var envoi = false
    @State private var membres = false
    @State private var aVoir: ColPiece?
    @State private var photo: PhotosPickerItem?
    @State private var choixDocument = false
    @State private var demanderAppel = false
    @State private var appel: SourceVisio?

    var body: some View {
        ScrollViewReader { defilement in
            List {
                if let e = erreurLecture { MessageErreur(texte: e) }
                if let liste = messages {
                    if encoreAvant { Button("Messages précédents") { Task { await precedents() } } }
                    if liste.isEmpty { Text("Aucun message.") }
                    ForEach(liste) { m in bulle(m, liste).id(m.id) }
                } else {
                    ProgressView().accessibilityLabel("Chargement")
                }
            }
            .onChange(of: messages?.last?.id) { _, id in
                if let id { defilement.scrollTo(id, anchor: .bottom) }
            }
        }
        .safeAreaInset(edge: .bottom) { saisie }
        .navigationTitle(conversation.nom)
        .navigationBarTitleDisplayMode(.inline)
        .masqueSiCapture()
        .toolbar {
            if peutAppeler { Button("Appeler") { demanderAppel = true } }
            Button("Membres et avis") { membres = true }
        }
        .confirmationDialog("Appeler en visio ?", isPresented: $demanderAppel, titleVisibility: .visible) {
            Button("Appeler") { appel = .appeler(conversationId: conversation.id) }
            Button("Annuler", role: .cancel) {}
        } message: {
            Text("Les membres de « \(conversation.nom) » seront sonnés.")
        }
        .navigationDestination(item: $appel) { s in
            SalleSeance(modele: modele, source: s) { appel = nil }
        }
        // Relecture tant que le fil est affiché au premier plan.
        .task(id: "\(releve)#\(phase == .active)") { await relire() }
        .onChange(of: photo) { _, item in
            guard let item else { return }
            Task {
                defer { photo = nil }
                let d = try? await item.loadTransferable(type: Data.self)
                retenir(d.flatMap { photoPreparee($0, nom: "photo-\(Int(Date().timeIntervalSince1970)).jpg") })
            }
        }
        .fileImporter(isPresented: $choixDocument, allowedContentTypes: typesDocuments) { r in
            if case .success(let url) = r { lire(url) }
        }
        .confirmationDialog("Envoyer ce message ?", isPresented: $confirmer, titleVisibility: .visible) {
            Button("Envoyer") { Task { await envoyer() } }
            Button("Annuler", role: .cancel) {}
        } message: {
            Text("À : \(conversation.nom)")
        }
        .confirmationDialog("Retirer ce message ?", isPresented: Binding(get: { aRetirer != nil }, set: { if !$0 { aRetirer = nil } }),
                            titleVisibility: .visible, presenting: aRetirer) { m in
            Button("Retirer", role: .destructive) { Task { await retirer(m) } }
            Button("Annuler", role: .cancel) {}
        } message: { _ in
            Text("Il ne sera plus visible des membres.")
        }
        .sheet(isPresented: $membres) {
            NavigationStack {
                MembresCollegues(modele: modele, moi: moi, conversation: conversation) { membres = false; quitte() }
                    .toolbar { Button("Fermer") { membres = false } }
            }
            .masqueSiCapture()
        }
        .sheet(item: $aVoir) { p in
            NavigationStack {
                VoirPiece(modele: modele, piece: p)
                    .toolbar { Button("Fermer") { aVoir = nil } }
            }
            .masqueSiCapture()
        }
    }

    @ViewBuilder
    private func bulle(_ m: ColMessage, _ liste: [ColMessage]) -> some View {
        VStack(alignment: .leading, spacing: 4) {
            Text((m.deMoi ? "Moi" : m.auteurNom) + " · " + Collegues.quand(m.creeLe) + (m.modifieLe != nil && !m.retire ? " · corrigé" : ""))
                .font(Academie.police(.caption)).foregroundStyle(.secondary)
            if let r = m.reponseA {
                Text("↪ " + (liste.first { $0.id == r }.map { "\($0.auteurNom) : \(Collegues.citation($0))" } ?? "Réponse à un message précédent"))
                    .font(Academie.police(.footnote)).lineLimit(1)
            }
            if m.retire {
                Text("Message retiré").foregroundStyle(.secondary)
            } else {
                if !m.corps.isEmpty { Text(m.corps) }
                ForEach(m.pieces) { p in
                    if let etat = Collegues.libelleEtatPiece(p.etat) {
                        Text("\(p.nom) : \(etat)").font(Academie.police(.subheadline))
                    } else {
                        Button("\(p.nom) (\(Collegues.libelleTaille(p.taille)))") { aVoir = p }.buttonStyle(.borderless)
                    }
                }
                HStack(spacing: 16) {
                    Button("Répondre") { correction = nil; reponseA = m }
                    if m.deMoi {
                        Button("Corriger") { reponseA = nil; piece = nil; sansPiece = nil; correction = m; texte = m.corps }
                        Button("Retirer") { aRetirer = m }
                    }
                }
                .font(Academie.police(.footnote))
                .buttonStyle(.borderless)
            }
        }
    }

    private var saisie: some View {
        VStack(alignment: .leading, spacing: 8) {
            if correction != nil {
                HStack {
                    Text("Correction d'un message")
                    Spacer()
                    Button("Annuler") { correction = nil; texte = "" }
                }
            }
            if let r = reponseA {
                HStack {
                    Text("Réponse à \(r.auteurNom) : \(Collegues.citation(r))").lineLimit(1)
                    Spacer()
                    Button("Annuler") { reponseA = nil }
                }
            }
            if let p = piece {
                HStack {
                    Text("\(p.nom) (\(Collegues.libelleTaille(p.octets.count)))").lineLimit(1)
                    Spacer()
                    Button("Retirer la pièce") { piece = nil; sansPiece = nil; releve += 1 }.disabled(envoi)
                }
            }
            if let e = erreur { MessageErreur(texte: e) }
            TextField("Message", text: $texte, axis: .vertical).lineLimit(1...4).textFieldStyle(.roundedBorder)
            HStack {
                if correction == nil {
                    PhotosPicker("Photo", selection: $photo, matching: .images).disabled(envoi)
                    Button("Document") { choixDocument = true }.disabled(envoi)
                }
                Spacer()
                Button(correction == nil ? "Envoyer" : "Enregistrer") {
                    if correction == nil { confirmer = true } else { Task { await corriger() } }
                }
                .buttonStyle(.borderedProminent)
                .disabled(envoi || Collegues.erreurMessage(texte, avecPiece: piece != nil) != nil)
            }
        }
        .padding()
        .background(.bar)
    }

    private func retenir(_ p: PieceChoisie?) {
        sansPiece = nil
        piece = p
        erreur = p == nil ? Collegues.pieceIllisible : nil
    }

    private func lire(_ url: URL) {
        let acces = url.startAccessingSecurityScopedResource()
        defer { if acces { url.stopAccessingSecurityScopedResource() } }
        if let n = (try? url.resourceValues(forKeys: [.fileSizeKey]))?.fileSize, n > Collegues.pieceMaxOctets {
            piece = nil
            erreur = Collegues.pieceTropLourde
            return
        }
        guard let d = try? Data(contentsOf: url), !d.isEmpty else { retenir(nil); return }
        let mime = UTType(filenameExtension: url.pathExtension)?.preferredMIMEType ?? "application/octet-stream"
        if ["image/jpeg", "image/png", "image/webp"].contains(mime) {
            retenir(photoPreparee(d, nom: url.deletingPathExtension().lastPathComponent + ".jpg"))
        } else if d.count > Collegues.pieceMaxOctets {
            piece = nil
            erreur = Collegues.pieceTropLourde
        } else {
            retenir(PieceChoisie(nom: url.lastPathComponent, mime: mime, octets: d))
        }
    }

    /// Relit la dernière page et marque lu jusqu'au dernier message reçu.
    @MainActor
    private func relire() async {
        guard phase == .active else { return }
        while !Task.isCancelled {
            await geste(modele, { erreurLecture = $0 }) {
                let recents = try await modele.client!.colMessages(conversation.id)
                if messages == nil { encoreAvant = recents.count >= Collegues.page }
                messages = Collegues.fusionner(messages ?? [], recents)
                erreurLecture = nil
                if let dernier = recents.last?.id, dernier != dernierLu {
                    try await modele.client!.colMarquerLu(conversation.id, messageId: dernier)
                    dernierLu = dernier
                }
            }
            try? await Task.sleep(nanoseconds: Collegues.rafraichirSecondes * 1_000_000_000)
        }
    }

    @MainActor
    private func precedents() async {
        guard let premier = messages?.first?.id else { return }
        await geste(modele, { erreur = $0 }) {
            let anciens = try await modele.client!.colMessages(conversation.id, avant: premier)
            encoreAvant = anciens.count >= Collegues.page
            messages = anciens + (messages ?? [])
        }
    }

    @MainActor
    private func envoyer() async {
        envoi = true
        erreur = nil
        defer { envoi = false }
        let corps = texte.trimmingCharacters(in: .whitespacesAndNewlines)
        let reponse = reponseA?.id
        let jointe = piece
        await geste(modele, { erreur = sansPiece != nil ? "Le message est envoyé, mais la pièce n'est pas jointe : \($0)" : $0 }) {
            let id: String
            if let deja = sansPiece {
                id = deja
            } else {
                let intention = Collegues.intentionEnvoi(conversation: conversation.id, corps: corps, reponseA: reponse,
                                                         piece: jointe.map { "\($0.nom):\($0.octets.count)" })
                // La clé sert aussi d'identifiant de message : même envoi, même message, même après une coupure.
                id = try await modele.cles.executer(intention) { (k: String) async throws -> String in
                    _ = try await modele.client!.colEcrire(conversation.id, ColNouveauMessage(id: k, corps: corps, reponseA: reponse, avecPieces: jointe != nil), cle: k)
                    return k
                }
            }
            if let p = jointe {
                // Le message est créé : un nouvel essai n'enverra plus que la pièce.
                sansPiece = id
                texte = ""
                reponseA = nil
                _ = try await modele.cles.executer("collegues-piece:\(id):\(p.nom):\(p.octets.count)") { (k: String) in
                    try await modele.client!.colJoindre(id, nom: p.nom, mime: p.mime, octets: p.octets, cle: k)
                }
            }
            texte = ""
            reponseA = nil
            piece = nil
            sansPiece = nil
            releve += 1
        }
    }

    @MainActor
    private func corriger() async {
        guard let c = correction else { return }
        envoi = true
        erreur = nil
        defer { envoi = false }
        let corps = texte.trimmingCharacters(in: .whitespacesAndNewlines)
        await geste(modele, { erreur = $0 }) {
            try await modele.client!.colCorriger(c.id, corps: corps)
            correction = nil
            texte = ""
            if let i = messages?.firstIndex(where: { $0.id == c.id }) { messages?[i].corps = corps }
            releve += 1
        }
    }

    @MainActor
    private func retirer(_ m: ColMessage) async {
        await geste(modele, { erreur = $0 }) {
            try await modele.client!.colRetirer(m.id)
            if let i = messages?.firstIndex(where: { $0.id == m.id }) {
                messages?[i].retire = true
                messages?[i].corps = ""
                messages?[i].pieces = []
            }
            releve += 1
        }
    }
}

private struct MembresCollegues: View {
    let modele: AppModele
    let moi: String
    let conversation: ColConversation
    let quitte: () -> Void
    @State private var version = 0
    @State private var erreur: String?
    @State private var confirmerDepart = false

    var body: some View {
        List {
            if let e = erreur { MessageErreur(texte: e) }
            Chargeur(modele: modele, cle: "col-detail#\(conversation.id)#\(version)", charger: { direct(try await modele.client!.colDetail(conversation.id)) }) { d, _ in
                Section("Me prévenir des nouveaux messages") {
                    Picker("Avis", selection: Binding(get: { d.conversation.avis }, set: { a in Task { await regler(a) } })) {
                        Text("Tous").tag("tout")
                        Text("Aucun").tag("rien")
                    }
                    .pickerStyle(.segmented)
                }
                Section("Membres") {
                    ForEach(d.membres) { m in
                        Ligne(titre: m.nom, detail: m.gerant && d.conversation.nature == "salon" ? "Gérant" : nil)
                    }
                }
                if d.conversation.nature == "salon" && d.conversation.membre {
                    Button("Quitter le salon", role: .destructive) { confirmerDepart = true }
                }
            }
        }
        .navigationTitle("Membres et avis")
        .navigationBarTitleDisplayMode(.inline)
        .confirmationDialog("Quitter ce salon ?", isPresented: $confirmerDepart, titleVisibility: .visible) {
            Button("Quitter", role: .destructive) { Task { await partir() } }
            Button("Annuler", role: .cancel) {}
        }
    }

    @MainActor
    private func regler(_ avis: String) async {
        erreur = nil
        await geste(modele, { erreur = $0 }) {
            try await modele.client!.colReglerAvis(conversation.id, avis: avis)
            version += 1
        }
    }

    @MainActor
    private func partir() async {
        erreur = nil
        await geste(modele, { erreur = $0 }) {
            try await modele.client!.colRetirerMembre(conversation.id, userId: moi)
            quitte()
        }
    }
}

/// Affichage dans l'appli (photo, PDF, texte) : ni partage ni copie durable.
private struct VoirPiece: View {
    let modele: AppModele
    let piece: ColPiece
    @State private var pdf: PDFDocument?
    @State private var image: UIImage?
    @State private var contenu: String?
    @State private var erreur: String?

    var body: some View {
        Group {
            if let p = pdf {
                VueSurPdf(document: p)
            } else if let i = image {
                ScrollView { Image(uiImage: i).resizable().scaledToFit().accessibilityLabel(piece.nom) }
            } else if let t = contenu {
                ScrollView { Text(t).padding().frame(maxWidth: .infinity, alignment: .leading) }
            } else if let e = erreur {
                Form { MessageErreur(texte: e) }
            } else {
                ProgressView("Ouverture…")
            }
        }
        .navigationTitle(piece.nom)
        .navigationBarTitleDisplayMode(.inline)
        .task { await charger() }
    }

    @MainActor
    private func charger() async {
        guard piece.mime.hasPrefix("image/") || piece.mime == "application/pdf" || piece.mime.hasPrefix("text/plain") else {
            erreur = Collegues.pieceNonAffichable
            return
        }
        await geste(modele, { erreur = $0 }) {
            let d = try await modele.client!.colTelecharger(piece.id)
            if piece.mime == "application/pdf" { pdf = PDFDocument(data: d) }
            else if piece.mime.hasPrefix("image/") { image = UIImage(data: d) }
            else { contenu = String(String(decoding: d, as: UTF8.self).prefix(20_000)) }
            if pdf == nil && image == nil && contenu == nil { erreur = Collegues.pieceIllisible }
        }
    }
}
#endif
