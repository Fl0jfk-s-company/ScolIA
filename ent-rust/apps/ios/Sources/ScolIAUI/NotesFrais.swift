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

/// Notes de frais (socle 48, CG6b ; CG-M1), miroir de `NotesFrais.kt` : photographier le ticket, saisir la dépense, soumettre sa note
/// et suivre son état ; pour un valideur, la liste « À valider » avec ouverture du justificatif, puis valider, refuser ou renvoyer.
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
                            if l.isEmpty { Text(vue == .mes ? "Aucune note de frais." : "Aucune note à valider.").font(.subheadline) }
                            ForEach(l) { x in
                                Button { info = nil; choisie = x } label: { Ligne(titre: NotesFrais.titre(x), detail: NotesFrais.detail(x)) }
                                    .buttonStyle(.plain)
                            }
                            Button("Actualiser") { recharger() }
                        }
                    }
                    Text("Les trajets au barème kilométrique et les notes de plusieurs dépenses se saisissent sur le web.").font(.footnote)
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

private struct NouvelleNdf: View {
    let modele: AppModele
    let onCreee: (NoteFrais) -> Void
    @State private var objet = ""
    @State private var date = Self.aujourdhui()
    @State private var nature = "repas"
    @State private var libelle = ""
    @State private var montant = ""
    @State private var tva = "0"
    @State private var justificatif: String?
    @State private var nomFichier = ""
    @State private var photoEnCours = false
    @State private var erreur: String?
    @State private var envoi = false
    @State private var confirmer = false
    @State private var appareil = false
    @State private var choixFichier = false
    @State private var photoLibrairie: PhotosPickerItem?

    private static func aujourdhui() -> String {
        let f = DateFormatter()
        f.dateFormat = "yyyy-MM-dd"
        f.timeZone = TimeZone(identifier: "Europe/Paris")
        f.locale = Locale(identifier: "en_US_POSIX")
        return f.string(from: Date())
    }

    private var corps: CreerNoteFraisBody? {
        NotesFrais.corps(objet: objet, date: date, nature: nature, libelle: libelle, montantTtc: montant, tva: tva, justificatifId: justificatif, aujourdhui: Self.aujourdhui())
    }

    var body: some View {
        Section("Nouvelle note de frais") {
            TextField("Objet de la note", text: $objet)
            Picker("Nature", selection: $nature) { ForEach(NotesFrais.natures, id: \.code) { Text($0.libelle).tag($0.code) } }
            TextField("Date de la dépense (AAAA-MM-JJ)", text: $date).keyboardType(.numbersAndPunctuation)
            TextField("Libellé", text: $libelle)
            TextField("Montant TTC (€)", text: $montant).keyboardType(.decimalPad)
            TextField("Dont TVA (%)", text: $tva).keyboardType(.decimalPad)
        }
        Section("Justificatif (obligatoire)") {
            Button("Photographier le ticket") { erreur = nil; appareil = true }.disabled(photoEnCours)
            PhotosPicker("Choisir une photo", selection: $photoLibrairie, matching: .images).disabled(photoEnCours)
            Button("Choisir un PDF ou une image") { erreur = nil; choixFichier = true }.disabled(photoEnCours)
            if photoEnCours { Text("Envoi du justificatif…").accessibilityAddTraits(.updatesFrequently) }
            if justificatif != nil {
                Text("Justificatif joint : \(nomFichier)").accessibilityAddTraits(.updatesFrequently)
                Button("Retirer le justificatif") { justificatif = nil; nomFichier = "" }
            }
            if let e = erreur { MessageErreur(texte: e) }
            Button("Créer la note") { erreur = nil; confirmer = true }.disabled(corps == nil || envoi || photoEnCours)
        }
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
                else { erreur = NotesFrais.messagePhotoIllisible }
            }
        }
        .confirmationDialog("Enregistrer cette note en brouillon ?", isPresented: $confirmer, titleVisibility: .visible) {
            Button("Enregistrer") { if let b = corps { Task { await creer(b) } } }
            Button("Annuler", role: .cancel) {}
        } message: {
            if let b = corps, let l = b.lignes.first {
                Text("\(b.objet) · \(NotesFrais.euros(l.montantTtcCentimes)) TTC. Vous la soumettrez ensuite à validation.")
            }
        }
    }

    @MainActor
    private func deposer(image: UIImage) async {
        let h = String(Int(Date().timeIntervalSince1970 * 1000))
        guard let (octets, nom) = PhotoJustificatif.depuis(image, horodatage: h) else { erreur = NotesFrais.messagePhotoIllisible; return }
        await envoyer(octets, nom)
    }

    @MainActor
    private func deposer(donnees: Data) async {
        let h = String(Int(Date().timeIntervalSince1970 * 1000))
        guard let (octets, nom) = PhotoJustificatif.depuis(donnees: donnees, horodatage: h) else { erreur = NotesFrais.messagePhotoIllisible; return }
        await envoyer(octets, nom)
    }

    @MainActor
    private func deposer(fichier url: URL) async {
        let acces = url.startAccessingSecurityScopedResource()
        defer { if acces { url.stopAccessingSecurityScopedResource() } }
        guard let d = try? Data(contentsOf: url) else { erreur = NotesFrais.messagePhotoIllisible; return }
        await deposer(donnees: d)
    }

    @MainActor
    private func envoyer(_ octets: Data, _ nom: String) async {
        photoEnCours = true
        erreur = nil
        defer { photoEnCours = false }
        do {
            let r: JustificatifDepose = try await modele.cles.executer(NotesFrais.intentionDeposer(nom, octets.count)) { (k: String) in
                try await modele.client!.deposerJustificatif(nom: nom, octets: octets, cle: k)
            }
            justificatif = r.objetId
            nomFichier = nom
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

    var body: some View {
        List {
            Section { Button("‹ Retour à la liste") { onRetour() } }
            if let e = erreur { Section { MessageErreur(texte: e) } }
            Chargeur(modele: modele, cle: "ndf-detail#\(note.id)#\(version)", charger: { direct(try await modele.client!.noteFrais(note.id)) }) { det, recharger in
                let x = det.note
                Ligne(titre: NotesFrais.titre(x), detail: NotesFrais.detail(x))
                if let m = x.motifDecision { Text("Motif : \(m)").font(.subheadline) }
                Text("Dépenses").font(.headline).accessibilityAddTraits(.isHeader)
                ForEach(det.lignes) { l in
                    Ligne(titre: l.libelle, detail: NotesFrais.ligne(l))
                    if l.justificatifObjetId != nil {
                        Button("Voir le justificatif") { Task { await voir(x.id, l.id) } }
                    }
                }
                ForEach(det.alertes, id: \.self) { Text($0).foregroundStyle(.red).font(.subheadline) }
                if !det.decisions.isEmpty {
                    Text("Historique").font(.headline).accessibilityAddTraits(.isHeader)
                    ForEach(Array(det.decisions.enumerated()), id: \.offset) { _, d in
                        Ligne(titre: (d.etape.isEmpty ? "étape" : d.etape) + " · " + d.decision, detail: d.motif)
                    }
                }
                if !aValider && NotesFrais.soumettable(x) && !NotesFrais.justificatifsComplets(det) {
                    Text("Un justificatif manque : joignez-le sur le web avant de soumettre.").foregroundStyle(.red).font(.subheadline)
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
