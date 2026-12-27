#if os(iOS)
import PhotosUI
import ScolIACore
import SwiftUI
import UIKit
import UniformTypeIdentifiers

private func direct<T>(_ v: T) -> Lecture<T> { Lecture(valeur: v, horsLigne: false, horodatage: Date()) }

let ecranNotesFrais = EcranDeclare(.notesFrais) { EcranNotesFrais(modele: $0.modele) }

/// Un geste en attente de confirmation : son code serveur, la question posée, et si un motif est exigé.
private struct GesteNdf: Identifiable {
    let code: String
    let libelle: String
    let question: String
    let motifObligatoire: Bool
    var id: String { code }
}

private enum VueNdf: String, CaseIterable, Identifiable {
    case mes = "Mes notes"
    case aValider = "À valider"
    case nouvelle = "Nouvelle"
    var id: String { rawValue }
}

/// Notes de frais (socle 48, CG6b ; CG-M1), miroir de `NotesFrais.kt` : photographier le ticket, saisir une ou plusieurs dépenses et des
/// trajets au barème kilométrique, joindre une pièce à une note encore ouverte, soumettre sa note et suivre son état ; pour un valideur, la liste « À valider » avec ouverture du justificatif, puis valider, refuser ou renvoyer.
/// Rien n'est mis en cache hors ligne ; chaque geste passe par une confirmation, et le serveur juge les droits, l'antivirus et les plafonds.
struct EcranNotesFrais: View {
    let modele: AppModele
    @State private var vue: VueNdf = .mes
    @State private var choisie: NoteFrais?
    @State private var version = 0
    @State private var info: String?

    var body: some View {
        Group {
            if let n = choisie {
                DetailNdf(modele: modele, note: n, aValider: vue == .aValider, onRetour: { choisie = nil; version += 1 }, onInfo: { info = $0 })
            } else {
                List {
                    if let i = info { Section { Text(i).accessibilityAddTraits(.updatesFrequently) } }
                    Section {
                        Picker("Vue", selection: $vue) { ForEach(VueNdf.allCases) { Text($0.rawValue).tag($0) } }
                            .pickerStyle(.segmented)
                            .onChange(of: vue) { _, _ in info = nil }
                    }
                    if vue == .nouvelle {
                        NouvelleNdf(modele: modele) { n in
                            info = "Note \(n.numero) enregistrée en brouillon."
                            version += 1
                            vue = .mes
                            choisie = n
                        }
                    } else {
                        let portee = vue == .mes ? "mes" : "a_valider"
                        Chargeur(modele: modele, cle: "ndf#\(portee)#\(version)", charger: {
                            do { return direct(NotesFrais.ordonner(try await modele.client!.notesFrais(portee: portee))) }
                            catch ErreurApi.interdit { return direct([NoteFrais]()) }
                        }) { l, recharger in
                            if l.isEmpty { Text(vue == .mes ? "Aucune note de frais." : "Aucune note à valider.").font(Academie.police(.subheadline)) }
                            ForEach(l) { x in
                                Button { info = nil; choisie = x } label: { Ligne(titre: NotesFrais.titre(x), detail: NotesFrais.detail(x)) }
                                    .buttonStyle(.plain)
                            }
                            Button("Actualiser") { recharger() }
                        }
                    }
                    Text("La comptabilisation et le règlement des notes se font sur le web.").font(Academie.police(.footnote))
                }
            }
        }
        .navigationTitle("Notes de frais")
        .masqueSiCapture()
    }
}

/// Appareil photo (UIImagePickerController) : rend l'image prise, ou rien si l'agent annule.
private struct AppareilPhoto: UIViewControllerRepresentable {
    let onImage: (UIImage?) -> Void

    func makeUIViewController(context: Context) -> UIImagePickerController {
        let p = UIImagePickerController()
        p.sourceType = UIImagePickerController.isSourceTypeAvailable(.camera) ? .camera : .photoLibrary
        p.delegate = context.coordinator
        return p
    }

    func updateUIViewController(_ vc: UIImagePickerController, context: Context) {}

    func makeCoordinator() -> Coordinateur { Coordinateur(onImage: onImage) }

    final class Coordinateur: NSObject, UIImagePickerControllerDelegate, UINavigationControllerDelegate {
        let onImage: (UIImage?) -> Void
        init(onImage: @escaping (UIImage?) -> Void) { self.onImage = onImage }
        func imagePickerController(_ picker: UIImagePickerController, didFinishPickingMediaWithInfo info: [UIImagePickerController.InfoKey: Any]) {
            onImage(info[.originalImage] as? UIImage)
        }
        func imagePickerControllerDidCancel(_ picker: UIImagePickerController) { onImage(nil) }
    }
}

/// Prépare le fichier d'un ticket : une photo est redessinée (orientation appliquée, métadonnées dont la position GPS retirées),
/// réduite à `NotesFrais.coteMaxPhoto` pixels de grand côté et recompressée en JPEG ; un PDF part tel quel. Jamais gardé sur disque.
private enum PhotoJustificatif {
    static func depuis(_ image: UIImage, horodatage: String) -> (Data, String)? {
        let (l, h) = NotesFrais.dimensionsReduites(largeur: Int(image.size.width * image.scale), hauteur: Int(image.size.height * image.scale))
        guard l > 0, h > 0 else { return nil }
        let format = UIGraphicsImageRendererFormat.default()
        format.scale = 1
        let rendu = UIGraphicsImageRenderer(size: CGSize(width: l, height: h), format: format).image { _ in
            image.draw(in: CGRect(x: 0, y: 0, width: l, height: h))
        }
        guard let jpeg = rendu.jpegData(compressionQuality: 0.82), NotesFrais.envoyable(octets: jpeg.count) else { return nil }
        return (jpeg, NotesFrais.nomJustificatif(horodatage: horodatage, extension: "jpg"))
    }

    static func depuis(donnees: Data, horodatage: String) -> (Data, String)? {
        if donnees.starts(with: Array("%PDF".utf8)) {
            return NotesFrais.envoyable(octets: donnees.count) ? (donnees, NotesFrais.nomJustificatif(horodatage: horodatage, extension: "pdf")) : nil
        }
        guard let image = UIImage(data: donnees) else { return nil }
        return depuis(image, horodatage: horodatage)
    }
}

/// Photographier un ticket ou choisir un fichier, puis le déposer : le serveur rend l'identifiant à joindre à la ligne. Rien n'est gardé
/// sur l'appareil, la position GPS de la photo est retirée avant l'envoi.
private struct SelecteurJustificatifNdf: View {
    let modele: AppModele
    let actif: Bool
    let onEnCours: (Bool) -> Void
    let onDepose: (String, String) -> Void
    let onErreur: (String?) -> Void
    @State private var appareil = false
    @State private var choixFichier = false
    @State private var photoLibrairie: PhotosPickerItem?

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            Button("Photographier le ticket") { onErreur(nil); appareil = true }.disabled(!actif)
            PhotosPicker("Choisir une photo", selection: $photoLibrairie, matching: .images).disabled(!actif)
            Button("Choisir un PDF ou une image") { onErreur(nil); choixFichier = true }.disabled(!actif)
        }
        .buttonStyle(.borderless)
        .fullScreenCover(isPresented: $appareil) {
            AppareilPhoto { image in
                appareil = false
                if let image { Task { await deposer(image: image) } }
            }
            .ignoresSafeArea()
        }
        .fileImporter(isPresented: $choixFichier, allowedContentTypes: [.pdf, .image]) { r in
            if case .success(let url) = r { Task { await deposer(fichier: url) } }
        }
        .onChange(of: photoLibrairie) { _, item in
            guard let item else { return }
            Task {
                defer { photoLibrairie = nil }
                if let d = try? await item.loadTransferable(type: Data.self) { await deposer(donnees: d) }
                else { onErreur(NotesFrais.messagePhotoIllisible) }
            }
        }
    }

    @MainActor
    private func deposer(image: UIImage) async {
        let h = String(Int(Date().timeIntervalSince1970 * 1000))
        guard let (octets, nom) = PhotoJustificatif.depuis(image, horodatage: h) else { onErreur(NotesFrais.messagePhotoIllisible); return }
        await envoyer(octets, nom)
    }

    @MainActor
    private func deposer(donnees: Data) async {
        let h = String(Int(Date().timeIntervalSince1970 * 1000))
        guard let (octets, nom) = PhotoJustificatif.depuis(donnees: donnees, horodatage: h) else { onErreur(NotesFrais.messagePhotoIllisible); return }
        await envoyer(octets, nom)
    }

    @MainActor
    private func deposer(fichier url: URL) async {
        let acces = url.startAccessingSecurityScopedResource()
        defer { if acces { url.stopAccessingSecurityScopedResource() } }
        guard let d = try? Data(contentsOf: url) else { onErreur(NotesFrais.messagePhotoIllisible); return }
        await deposer(donnees: d)
    }

    @MainActor
    private func envoyer(_ octets: Data, _ nom: String) async {
        onEnCours(true)
        onErreur(nil)
        defer { onEnCours(false) }
        do {
            let r: JustificatifDepose = try await modele.cles.executer(NotesFrais.intentionDeposer(nom, octets.count)) { (k: String) in
                try await modele.client!.deposerJustificatif(nom: nom, octets: octets, cle: k)
            }
            onDepose(r.objetId, nom)
        } catch ErreurApi.nonAuthentifie {
            modele.sessionPerdue()
        } catch ErreurApi.appliTropAncienne(let m) {
            modele.miseAJourRequise = m
        } catch ErreurApi.horsLigne {
            onErreur(NotesFrais.messageCoupure)
        } catch {
            onErreur(error.localizedDescription)
        }
    }
}

private func aujourdhuiNdf() -> String {
    let f = DateFormatter()
    f.dateFormat = "yyyy-MM-dd"
    f.timeZone = TimeZone(identifier: "Europe/Paris")
    f.locale = Locale(identifier: "en_US_POSIX")
    return f.string(from: Date())
}

/// Saisie d'une ligne : une dépense (nature, montant, TVA, justificatif obligatoire) ou un trajet au barème kilométrique (trajet,
/// distance, puissance fiscale, estimation de l'indemnité). Rend la ligne validée à `onLigne` ; le serveur reste seul juge à l'envoi.
private struct FormulaireLigneNdf: View {
    let modele: AppModele
    let libelleAjout: String
    /// Rend vrai si la saisie peut être vidée (faux tant que la ligne attend sa confirmation).
    let onLigne: (LigneNoteFraisBody) -> Bool
    @State private var trajetMode = false
    @State private var date = aujourdhuiNdf()
    @State private var nature = "repas"
    @State private var libelle = ""
    @State private var montant = ""
    @State private var tva = "0"
    @State private var justificatif: String?
    @State private var nomFichier = ""
    @State private var photoEnCours = false
    @State private var trajet = ""
    @State private var km = ""
    @State private var cv = ""
    @State private var erreur: String?
    @State private var estimation: (signature: String, valeur: EstimationKm)?
    @State private var estimationEnCours = false

    private var ligne: LigneNoteFraisBody? {
        trajetMode
            ? NotesFrais.ligneTrajet(date: date, libelle: libelle, trajet: trajet, distanceKm: km, cvFiscaux: cv, aujourdhui: aujourdhuiNdf())
            : NotesFrais.ligneDepense(date: date, nature: nature, libelle: libelle, montantTtc: montant, tva: tva, justificatifId: justificatif, aujourdhui: aujourdhuiNdf())
    }

    private var signature: String { "\(date)|\(km)|\(cv)" }

    var body: some View {
        Group {
            Picker("Type de ligne", selection: $trajetMode) {
                Text("Dépense").tag(false)
                Text("Trajet kilométrique").tag(true)
            }
            .pickerStyle(.segmented)
            .onChange(of: trajetMode) { _, _ in erreur = nil }
            if !trajetMode {
                Picker("Nature", selection: $nature) { ForEach(NotesFrais.natures, id: \.code) { Text($0.libelle).tag($0.code) } }
            }
            TextField(trajetMode ? "Date du trajet (AAAA-MM-JJ)" : "Date de la dépense (AAAA-MM-JJ)", text: $date).keyboardType(.numbersAndPunctuation)
            TextField("Libellé", text: $libelle)
            if trajetMode {
                TextField("Trajet (départ, arrivée, motif)", text: $trajet)
                TextField("Distance (km)", text: $km).keyboardType(.numberPad)
                TextField("Puissance fiscale (CV)", text: $cv).keyboardType(.numberPad)
                Button(estimationEnCours ? "Estimation…" : "Estimer l'indemnité") { Task { await estimer() } }
                    .disabled(ligne == nil || estimationEnCours)
                if let e = estimation, e.signature == signature {
                    Text("Indemnité estimée : \(NotesFrais.euros(e.valeur.indemniteCentimes)) (\(e.valeur.cumulAvantKm) km déjà indemnisés cette année). Le barème du serveur fait foi à l'enregistrement.")
                        .font(Academie.police(.subheadline))
                        .accessibilityAddTraits(.updatesFrequently)
                }
                Text("Un trajet n'a pas de justificatif : le barème le justifie.").font(Academie.police(.footnote))
            } else {
                TextField("Montant TTC (€)", text: $montant).keyboardType(.decimalPad)
                TextField("Dont TVA (%)", text: $tva).keyboardType(.decimalPad)
                Text("Justificatif (obligatoire)").font(Academie.police(.headline)).accessibilityAddTraits(.isHeader)
                SelecteurJustificatifNdf(modele: modele, actif: !photoEnCours, onEnCours: { photoEnCours = $0 },
                                         onDepose: { id, nom in justificatif = id; nomFichier = nom }, onErreur: { erreur = $0 })
                if photoEnCours { Text("Envoi du justificatif…").accessibilityAddTraits(.updatesFrequently) }
                if justificatif != nil {
                    Text("Justificatif joint : \(nomFichier)").accessibilityAddTraits(.updatesFrequently)
                    Button("Retirer le justificatif") { justificatif = nil; nomFichier = "" }
                }
            }
            if let e = erreur { MessageErreur(texte: e) }
            Button(libelleAjout) {
                guard let l = ligne else { return }
                if onLigne(l) {
                    libelle = ""; montant = ""; justificatif = nil; nomFichier = ""; trajet = ""; km = ""; erreur = nil
                }
            }
            .disabled(ligne == nil || photoEnCours)
        }
    }

    @MainActor
    private func estimer() async {
        guard let l = ligne, let d = l.distanceKm, let c = l.cvFiscaux else { return }
        estimationEnCours = true
        erreur = nil
        defer { estimationEnCours = false }
        let sig = signature
        do {
            estimation = (sig, try await modele.client!.estimerKm(date: l.dateDepense, distanceKm: d, cvFiscaux: c))
        } catch ErreurApi.nonAuthentifie {
            modele.sessionPerdue()
        } catch {
            erreur = error.localizedDescription
        }
    }
}

private struct NouvelleNdf: View {
    let modele: AppModele
    let onCreee: (NoteFrais) -> Void
    @State private var objet = ""
    @State private var lignes: [LigneNoteFraisBody] = []
    @State private var erreur: String?
    @State private var envoi = false
    @State private var confirmer = false

    private var corps: CreerNoteFraisBody? { NotesFrais.note(objet: objet, lignes: lignes) }

    var body: some View {
        Section("Nouvelle note de frais") {
            TextField("Objet de la note", text: $objet)
        }
        Section("Lignes de la note") {
            if lignes.isEmpty { Text("Ajoutez une dépense ou un trajet : une note peut en porter plusieurs.").font(Academie.police(.subheadline)) }
            ForEach(Array(lignes.enumerated()), id: \.offset) { i, l in
                HStack {
                    Text(NotesFrais.resume(l)).font(Academie.police(.subheadline))
                    Spacer()
                    Button("Retirer") { lignes.remove(at: i) }.buttonStyle(.borderless)
                }
            }
        }
        Section("Ajouter une ligne") {
            FormulaireLigneNdf(modele: modele, libelleAjout: "Ajouter à la note") { l in
                lignes.append(l)
                return true
            }
        }
        Section {
            if let e = erreur { MessageErreur(texte: e) }
            Button("Créer la note") { erreur = nil; confirmer = true }.disabled(corps == nil || envoi)
        }
        .confirmationDialog("Enregistrer cette note en brouillon ?", isPresented: $confirmer, titleVisibility: .visible) {
            Button("Enregistrer") { if let b = corps { Task { await creer(b) } } }
            Button("Annuler", role: .cancel) {}
        } message: {
            if let b = corps {
                Text("\(b.objet) · \(b.lignes.count) ligne(s) · \(NotesFrais.euros(NotesFrais.totalDepenses(b.lignes))) TTC de dépenses"
                    + (b.lignes.contains { $0.nature == NotesFrais.natureKm } ? ", trajets chiffrés par le barème" : "")
                    + ". Vous la soumettrez ensuite à validation.")
            }
        }
    }

    @MainActor
    private func creer(_ b: CreerNoteFraisBody) async {
        envoi = true
        defer { envoi = false }
        do {
            let d: NoteFraisDetail = try await modele.cles.executer(NotesFrais.intentionCreer(b)) { (k: String) in try await modele.client!.creerNoteFrais(b, cle: k) }
            onCreee(d.note)
        } catch ErreurApi.nonAuthentifie {
            modele.sessionPerdue()
        } catch ErreurApi.appliTropAncienne(let m) {
            modele.miseAJourRequise = m
        } catch ErreurApi.horsLigne {
            erreur = NotesFrais.messageCoupure
        } catch {
            erreur = error.localizedDescription
        }
    }
}

/// Modification d'une note ouverte en attente de confirmation : la question posée et toutes les lignes à enregistrer (`PUT`).
private struct ModifNdf: Identifiable {
    let question: String
    let lignes: [LigneNoteFraisBody]
    var id: String { question }
}

private struct DetailNdf: View {
    let modele: AppModele
    let note: NoteFrais
    let aValider: Bool
    let onRetour: () -> Void
    let onInfo: (String) -> Void
    @Environment(\.openURL) private var ouvrirURL
    @State private var version = 0
    @State private var geste: GesteNdf?
    @State private var motif = ""
    @State private var envoi = false
    @State private var erreur: String?
    @State private var modif: ModifNdf?
    /// Modification qui n'a pas abouti : elle se renvoie telle quelle, sans reprendre la photo.
    @State private var echec: ModifNdf?
    @State private var ajout = false
    @State private var pieceEnCours = false

    var body: some View {
        List {
            Section { Button("‹ Retour à la liste") { onRetour() } }
            if let e = erreur { Section { MessageErreur(texte: e) } }
            Chargeur(modele: modele, cle: "ndf-detail#\(note.id)#\(version)", charger: { direct(try await modele.client!.noteFrais(note.id)) }) { det, recharger in
                let x = det.note
                Ligne(titre: NotesFrais.titre(x), detail: NotesFrais.detail(x))
                if let m = x.motifDecision { Text("Motif : \(m)").font(Academie.police(.subheadline)) }
                Text("Dépenses et trajets").font(Academie.police(.headline)).accessibilityAddTraits(.isHeader)
                ForEach(det.lignes) { l in
                    Ligne(titre: l.libelle, detail: NotesFrais.ligne(l))
                    if l.justificatifObjetId != nil {
                        Button("Voir le justificatif") { Task { await voir(x.id, l.id) } }
                    }
                    if !aValider && NotesFrais.piecePossible(x, l) {
                        // Une pièce se joint à une dépense d'une note encore ouverte ; la note est ré-enregistrée avec ses autres lignes inchangées.
                        Text("Joindre le justificatif de « \(l.libelle) »").font(Academie.police(.subheadline)).accessibilityAddTraits(.isHeader)
                        SelecteurJustificatifNdf(modele: modele, actif: !pieceEnCours, onEnCours: { pieceEnCours = $0 },
                                                 onDepose: { objet, nom in
                                                     modif = ModifNdf(question: "Joindre « \(nom) » à la dépense « \(l.libelle) » ?",
                                                                      lignes: NotesFrais.avecPiece(det.lignes, ligneId: l.id, objetId: objet))
                                                 },
                                                 onErreur: { erreur = $0 })
                    }
                }
                if let m = echec {
                    Text("Non enregistré : \(m.question)").font(Academie.police(.subheadline))
                    Button("Réessayer l'enregistrement") { Task { await modifier(m) } }.disabled(envoi)
                }
                if pieceEnCours { Text("Envoi du justificatif…").accessibilityAddTraits(.updatesFrequently) }
                if !aValider && NotesFrais.modifiable(x) {
                    Button(ajout ? "Fermer la saisie" : "Ajouter une dépense ou un trajet") { ajout.toggle() }
                    if ajout {
                        FormulaireLigneNdf(modele: modele, libelleAjout: "Ajouter à la note") { neuve in
                            erreur = nil
                            if let lignes = NotesFrais.avecLigne(det.lignes, neuve) {
                                modif = ModifNdf(question: "Ajouter « \(neuve.libelle) » (\(NotesFrais.resume(neuve))) à la note \(x.numero) ?", lignes: lignes)
                            } else {
                                erreur = "Une note porte au plus \(NotesFrais.maxLignes) lignes."
                            }
                            // La saisie et sa photo restent jusqu'à l'enregistrement, qui ferme le formulaire.
                            return false
                        }
                    }
                }
                ForEach(det.alertes, id: \.self) { Text($0).foregroundStyle(.red).font(Academie.police(.subheadline)) }
                if !det.decisions.isEmpty {
                    Text("Historique").font(Academie.police(.headline)).accessibilityAddTraits(.isHeader)
                    ForEach(Array(det.decisions.enumerated()), id: \.offset) { _, d in
                        Ligne(titre: (d.etape.isEmpty ? "étape" : d.etape) + " · " + d.decision, detail: d.motif)
                    }
                }
                if !aValider && NotesFrais.soumettable(x) && !NotesFrais.justificatifsComplets(det) {
                    Text("Un justificatif manque : joignez-le à la dépense concernée avant de soumettre.").foregroundStyle(.red).font(Academie.police(.subheadline))
                }
                if !aValider && NotesFrais.soumettable(x) {
                    Button("Soumettre") { demander(GesteNdf(code: "soumettre", libelle: "Soumettre", question: NotesFrais.questionSoumettre(x), motifObligatoire: false)) }
                        .disabled(!NotesFrais.justificatifsComplets(det))
                }
                if aValider && NotesFrais.decidable(x) {
                    Button("Valider") { demander(GesteNdf(code: "valider", libelle: "Valider", question: NotesFrais.questionValider(x), motifObligatoire: false)) }
                    Button("Renvoyer") { demander(GesteNdf(code: "renvoyer", libelle: "Renvoyer", question: NotesFrais.questionRenvoyer(x), motifObligatoire: true)) }
                    Button("Refuser", role: .destructive) { demander(GesteNdf(code: "refuser", libelle: "Refuser", question: NotesFrais.questionRefuser(x), motifObligatoire: true)) }
                }
                if !aValider && NotesFrais.annulable(x) {
                    Button("Annuler la note", role: .destructive) { demander(GesteNdf(code: "annuler", libelle: "Annuler la note", question: NotesFrais.questionAnnuler(x), motifObligatoire: true)) }
                }
                Button("Actualiser") { recharger() }
            }
        }
        .sheet(item: $geste) { g in feuille(g) }
        .confirmationDialog(modif?.question ?? "", isPresented: Binding(get: { modif != nil }, set: { if !$0 { modif = nil } }), titleVisibility: .visible) {
            if let m = modif {
                Button("Enregistrer") { Task { await modifier(m) } }
                Button("Retour", role: .cancel) {}
            }
        }
    }

    @MainActor
    private func modifier(_ m: ModifNdf) async {
        envoi = true
        erreur = nil
        echec = nil
        defer { envoi = false; modif = nil }
        do {
            let _: NoteFraisDetail = try await modele.cles.executer(NotesFrais.intentionModifier(note.id, m.lignes)) { (k: String) in
                try await modele.client!.modifierNoteFrais(note.id, lignes: m.lignes, cle: k)
            }
            onInfo("Note \(note.numero) : enregistrée.")
            ajout = false
            version += 1
        } catch ErreurApi.nonAuthentifie {
            modele.sessionPerdue()
        } catch ErreurApi.appliTropAncienne(let mm) {
            modele.miseAJourRequise = mm
        } catch ErreurApi.horsLigne {
            erreur = NotesFrais.messageCoupure
            echec = m
        } catch {
            erreur = error.localizedDescription
            echec = m
        }
    }

    @MainActor
    private func voir(_ noteId: String, _ ligneId: String) async {
        do {
            let c = modele.client!
            let lien = try await c.lienJustificatif(note: noteId, ligne: ligneId)
            if let u = URL(string: NotesFrais.adresseAbsolue(base: c.baseURL.absoluteString, url: lien.url)) { ouvrirURL(u) }
        } catch ErreurApi.nonAuthentifie {
            modele.sessionPerdue()
        } catch {
            erreur = error.localizedDescription
        }
    }

    private func demander(_ g: GesteNdf) {
        motif = ""
        erreur = nil
        geste = g
    }

    private func feuille(_ g: GesteNdf) -> some View {
        NavigationStack {
            Form {
                Section { Text(g.question) }
                if g.motifObligatoire {
                    Section("Motif (obligatoire)") {
                        TextField("Motif", text: $motif, axis: .vertical).lineLimit(2...6)
                    }
                }
                Section {
                    Button(g.libelle) { Task { await executer(g) } }
                        .disabled(envoi || (g.motifObligatoire && !NotesFrais.motifRecevable(motif)))
                    Button("Annuler", role: .cancel) { geste = nil }.disabled(envoi)
                }
            }
            .navigationTitle("Confirmer")
            .navigationBarTitleDisplayMode(.inline)
        }
        .masqueSiCapture()
    }

    @MainActor
    private func executer(_ g: GesteNdf) async {
        envoi = true
        erreur = nil
        defer { envoi = false; geste = nil }
        let m = motif
        do {
            let _: NoteFraisDetail = try await modele.cles.executer(NotesFrais.intention(g.code, note.id, motif: m)) { (k: String) in
                let c = modele.client!
                switch g.code {
                case "soumettre": return try await c.soumettreNoteFrais(note.id, cle: k)
                case "valider": return try await c.validerNoteFrais(note.id, cle: k)
                case "refuser": return try await c.refuserNoteFrais(note.id, motif: m, cle: k)
                case "renvoyer": return try await c.renvoyerNoteFrais(note.id, motif: m, cle: k)
                default: return try await c.annulerNoteFrais(note.id, motif: m, cle: k)
                }
            }
            onInfo("Note \(note.numero) : \(g.libelle.lowercased()) enregistré.")
            version += 1
        } catch ErreurApi.nonAuthentifie {
            modele.sessionPerdue()
        } catch ErreurApi.appliTropAncienne(let mm) {
            modele.miseAJourRequise = mm
        } catch ErreurApi.horsLigne {
            erreur = NotesFrais.messageCoupure
            version += 1
        } catch {
            erreur = error.localizedDescription
            version += 1
        }
    }
}
#endif
