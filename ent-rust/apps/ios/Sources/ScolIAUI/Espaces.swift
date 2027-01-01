#if os(iOS)
import ScolIACore
import SwiftUI
import PhotosUI
import UIKit
import UniformTypeIdentifiers

/// Où l'on est : un espace et, éventuellement, un dossier.
private struct LieuEspace: Hashable {
    let espaceId: String
    let dossierId: String?
    let titre: String
}

/// Espaces de travail des personnels (socle 32), miroir de `Espaces.kt`.
struct EcranEspaces: View {
    let modele: AppModele

    @State private var trouve: LieuEspace?

    var body: some View {
        List {
            RechercheEspaces(modele: modele) { r in
                trouve = LieuEspace(espaceId: r.espaceId, dossierId: r.dossier ? r.id : r.dossierParentId,
                                    titre: r.dossier ? r.nom : r.espaceLibelle)
            }
            Chargeur(modele: modele, cle: "espaces", charger: {
                _ = try await modele.client!.ouvrirMonEspace()
                return Lecture(valeur: try await modele.client!.espaces(), horsLigne: false, horodatage: Date())
            }) { (liste: [EspaceTravail], _) in
                ForEach(liste) { e in
                    NavigationLink {
                        DossierOuvert(modele: modele, lieu: LieuEspace(espaceId: e.id, dossierId: nil, titre: e.libelle))
                    } label: {
                        VStack(alignment: .leading, spacing: 2) {
                            Text(e.libelle).font(Academie.police(.headline))
                            Text(e.typeEspace == "personnel" ? "Personnel" : "\(e.nbMembres) membre(s)")
                                .font(Academie.police(.subheadline)).foregroundStyle(.secondary)
                        }
                        .accessibilityElement(children: .combine)
                    }
                }
            }
        }
        .navigationTitle("Mes espaces")
        .navigationDestination(item: $trouve) { lieu in DossierOuvert(modele: modele, lieu: lieu) }
    }
}

/// Un fichier prêt à être enregistré par le sélecteur du système.
private struct FichierExporte: FileDocument {
    static var readableContentTypes: [UTType] { [.data] }
    let donnees: Data
    init(donnees: Data) { self.donnees = donnees }
    init(configuration: ReadConfiguration) throws { donnees = configuration.file.regularFileContents ?? Data() }
    func fileWrapper(configuration: WriteConfiguration) throws -> FileWrapper { FileWrapper(regularFileWithContents: donnees) }
}

private struct DossierOuvert: View {
    let modele: AppModele
    let lieu: LieuEspace
    @State private var version = 0
    @State private var occupe = false
    @State private var message: String?
    @State private var erreur: String?
    @State private var choixFichier = false
    @State private var photosChoisies: [PhotosPickerItem] = []
    @State private var nouveauDossier = false
    @State private var nomDossier = ""
    @State private var exporte: FichierExporte?
    @State private var nomExporte = ""
    @State private var enregistrement = false
    @State private var aPartager: FichierEspace?
    @State private var versionsDe: FichierEspace?
    @State private var aCommenter: FichierEspace?
    @State private var pageLue: NoteEspace?
    @Environment(\.openURL) private var ouvrirAdresse
    @State private var peutEcrireVersions = false
    @State private var corbeille = false
    @State private var membres = false
    @State private var aJeter: AJeter?
    @Environment(\.dismiss) private var sortir

    var body: some View {
        List {
            if let m = message { Text(m) }
            if let e = erreur { MessageErreur(texte: e) }
            if occupe { ProgressView("Un instant…") }
            Chargeur(modele: modele, cle: "contenu-\(lieu.espaceId)-\(lieu.dossierId ?? "")#\(version)", charger: {
                Lecture(valeur: try await modele.client!.contenuEspace(lieu.espaceId, dossier: lieu.dossierId), horsLigne: false, horodatage: Date())
            }) { (c: ContenuEspace, _) in
                if c.peutEcrire {
                    Section {
                        Button("Envoyer un fichier") { choixFichier = true }.disabled(occupe)
                        PhotosPicker("Photos en un PDF", selection: $photosChoisies, maxSelectionCount: PdfPhotos.max, matching: .images).disabled(occupe)
                        Button("Nouveau dossier") { nomDossier = ""; nouveauDossier = true }.disabled(occupe)
                    }
                }
                if lieu.dossierId == nil && c.role != nil {
                    Section {
                        Button("Membres") { membres = true }
                        Button("Corbeille") { corbeille = true }
                    }
                }
                if c.dossiers.isEmpty && c.elements.isEmpty { Text("Dossier vide.") }
                ForEach(c.dossiers) { d in
                    NavigationLink {
                        DossierOuvert(modele: modele, lieu: LieuEspace(espaceId: lieu.espaceId, dossierId: d.id, titre: d.nom))
                    } label: {
                        Label("\(d.nom) (\(d.nbElements))", systemImage: "folder")
                    }
                    .swipeActions {
                        if c.peutEcrire { Button("Corbeille") { aJeter = AJeter(id: d.id, nom: d.nom + "/", dossier: true) } }
                    }
                }
                ForEach(c.elements) { f in
                    VStack(alignment: .leading, spacing: 4) {
                        Text(f.nom).font(Academie.police(.headline))
                        Text(Espaces.detail(f)).font(Academie.police(.subheadline)).foregroundStyle(.secondary)
                        if f.estNote {
                            HStack {
                                Button("Ouvrir") { ouvrirNote(f) }.disabled(occupe)
                                Button("Commentaires") { aCommenter = f }
                                if c.peutEcrire { Button("Corbeille") { aJeter = AJeter(id: f.id, nom: f.nom, dossier: false) }.disabled(occupe) }
                            }
                            .buttonStyle(.borderless)
                        } else if f.etat != "analyse" {
                            Button("Commentaires") { aCommenter = f }.buttonStyle(.borderless)
                            HStack {
                                Button("Enregistrer") { enregistrer(f) }.disabled(occupe)
                                if c.role != nil { Button("Partager") { aPartager = f }.disabled(occupe) }
                            }
                            .buttonStyle(.borderless)
                        }
                        if !f.estNote {
                            HStack {
                                Button("Versions") { peutEcrireVersions = c.peutEcrire; versionsDe = f }.disabled(occupe)
                                if c.peutEcrire { Button("Corbeille") { aJeter = AJeter(id: f.id, nom: f.nom, dossier: false) }.disabled(occupe) }
                            }
                            .buttonStyle(.borderless)
                        }
                    }
                }
            }
        }
        .sheet(item: $pageLue) { n in
            NavigationStack {
                ScrollView { Text(n.texte ?? "").frame(maxWidth: .infinity, alignment: .leading).padding() }
                    .navigationTitle(n.nom)
                    .toolbar { Button("Fermer") { pageLue = nil } }
            }
        }
        .sheet(item: $aCommenter) { f in VueCommentaires(modele: modele, elementId: f.id, nom: f.nom) }
        .navigationTitle(lieu.titre)
        .masqueSiCapture()
        .fileImporter(isPresented: $choixFichier, allowedContentTypes: [.data]) { r in
            if case .success(let url) = r { envoyer(url) }
        }
        .onChange(of: photosChoisies) { _, choix in
            if !choix.isEmpty { envoyerPhotos(choix) }
        }
        .fileExporter(isPresented: $enregistrement, document: exporte, contentType: .data, defaultFilename: nomExporte) { r in
            if case .success = r { message = "« \(nomExporte) » enregistré." }
            exporte = nil
        }
        .alert("Nouveau dossier", isPresented: $nouveauDossier) {
            TextField("Nom", text: $nomDossier)
            Button("Créer") { creerDossier() }
            Button("Annuler", role: .cancel) {}
        }
        .alert("Mettre à la corbeille ?", isPresented: Binding(get: { aJeter != nil }, set: { if !$0 { aJeter = nil } }), presenting: aJeter) { j in
            Button("Mettre à la corbeille", role: .destructive) { jeter(j) }
            Button("Annuler", role: .cancel) {}
        } message: { j in
            Text("« \(j.nom) » pourra être restauré depuis la corbeille.")
        }
        .sheet(item: $versionsDe) { f in
            VersionsFichier(modele: modele, fichier: f, peutEcrire: peutEcrireVersions, enregistrer: { v in
                versionsDe = nil
                enregistrer(f, version: v.numero)
            }, restaurer: { v in
                versionsDe = nil
                lancer {
                    try await modele.client!.restaurerVersionEspace(f.id, numero: v.numero)
                    return "La version \(v.numero) est de nouveau la version actuelle."
                }
            })
        }
        .sheet(isPresented: $corbeille) {
            CorbeilleEspace(modele: modele, espaceId: lieu.espaceId) { l in
                corbeille = false
                lancer {
                    try await modele.client!.restaurerCorbeilleEspace(l)
                    return "« \(l.nom) » est restauré."
                }
            }
        }
        .sheet(isPresented: $membres) {
            MembresEspace(modele: modele, espaceId: lieu.espaceId, agir: { dit, action in
                membres = false
                lancer { try await action(); return dit }
            }, quitter: {
                membres = false
                lancer {
                    try await modele.client!.quitterEspace(lieu.espaceId)
                    sortir()
                    return nil
                }
            })
        }
        .sheet(item: $aPartager) { f in
            PartageFichier(modele: modele, fichier: f) { c in
                aPartager = nil
                partager(f, avec: c)
            }
        }
    }

    /// Une action à la fois ; les erreurs du serveur sont dites telles quelles.
    private func lancer(_ action: @escaping @MainActor () async throws -> String?) {
        guard !occupe else { return }
        occupe = true
        message = nil
        erreur = nil
        Task { @MainActor in
            defer { occupe = false }
            do {
                message = try await action()
                version += 1
            } catch ErreurApi.nonAuthentifie {
                modele.sessionPerdue()
            } catch ErreurApi.appliTropAncienne(let m) {
                modele.miseAJourRequise = m
            } catch ErreurApi.horsLigne {
                erreur = "Pas de réseau : rien n'a été envoyé ni enregistré."
            } catch {
                erreur = error.localizedDescription
            }
        }
    }

    private func jeter(_ j: AJeter) {
        lancer {
            if j.dossier { try await modele.client!.mettreDossierCorbeille(j.id) } else { try await modele.client!.mettreFichierCorbeille(j.id) }
            return "« \(j.nom) » est dans la corbeille."
        }
    }

    private func ouvrirNote(_ f: FichierEspace) {
        lancer {
            let n = try await modele.client!.noteEspace(f.id)
            if n.nature == "lien", let brute = n.url, let url = URL(string: brute) {
                ouvrirAdresse(url)
            } else {
                pageLue = n
            }
            return nil
        }
    }

    private func enregistrer(_ f: FichierEspace, version numero: Int? = nil) {
        lancer {
            exporte = FichierExporte(donnees: try await modele.client!.octetsFichierEspace(f.id, version: numero))
            nomExporte = f.nom
            enregistrement = true
            return nil
        }
    }

    private func envoyer(_ url: URL) {
        lancer {
            let ouvert = url.startAccessingSecurityScopedResource()
            defer { if ouvert { url.stopAccessingSecurityScopedResource() } }
            let nom = url.lastPathComponent
            let taille = (try url.resourceValues(forKeys: [.fileSizeKey])).fileSize ?? 0
            if let m = Espaces.refus(nom: nom, taille: taille) {
                erreur = m
                return nil
            }
            let octets = try Data(contentsOf: url)
            let mime = UTType(filenameExtension: url.pathExtension)?.preferredMIMEType
            try await modele.client!.envoyerFichierEspace(lieu.espaceId, dossier: lieu.dossierId, nom: nom, mime: mime, octets: octets)
            return "« \(nom) » envoyé. L'antivirus le vérifie avant qu'il soit visible des autres."
        }
    }

    /// ET13 : plusieurs photos deviennent un seul PDF (la réécriture en JPEG retire aussi le lieu de prise de vue).
    private func envoyerPhotos(_ choix: [PhotosPickerItem]) {
        photosChoisies = []
        lancer {
            var photos: [PdfPhotos.Photo] = []
            for item in choix {
                guard let donnees = try await item.loadTransferable(type: Data.self), let image = UIImage(data: donnees),
                      let photo = photoPourPdf(image) else {
                    erreur = "Une des photos est illisible."
                    return nil
                }
                photos.append(photo)
            }
            let format = DateFormatter()
            format.locale = Locale(identifier: "fr_FR")
            format.dateFormat = "yyyy-MM-dd HHmm"
            let nom = PdfPhotos.nom(format.string(from: Date()))
            let octets = PdfPhotos.assembler(photos)
            if let m = Espaces.refus(nom: nom, taille: octets.count) {
                erreur = m
                return nil
            }
            try await modele.client!.envoyerFichierEspace(lieu.espaceId, dossier: lieu.dossierId, nom: nom, mime: "application/pdf", octets: octets)
            return "« \(nom) » envoyé. L'antivirus le vérifie avant qu'il soit visible des autres."
        }
    }

    /// Grand côté ramené à 1600 pixels ; le redessin applique l'orientation.
    private func photoPourPdf(_ image: UIImage) -> PdfPhotos.Photo? {
        let echelle = min(1, 1600 / max(image.size.width, image.size.height, 1))
        let taille = CGSize(width: (image.size.width * echelle).rounded(), height: (image.size.height * echelle).rounded())
        let format = UIGraphicsImageRendererFormat()
        format.scale = 1
        format.preferredRange = .standard
        format.opaque = true
        let reduite = UIGraphicsImageRenderer(size: taille, format: format).image { _ in image.draw(in: CGRect(origin: .zero, size: taille)) }
        guard let jpeg = reduite.jpegData(compressionQuality: 0.8) else { return nil }
        return PdfPhotos.Photo(jpeg: jpeg, largeur: Int(taille.width), hauteur: Int(taille.height))
    }

    private func creerDossier() {
        let nom = nomDossier.trimmingCharacters(in: .whitespaces)
        guard !nom.isEmpty else { return }
        lancer {
            _ = try await modele.client!.creerDossierEspace(lieu.espaceId, parent: lieu.dossierId, nom: nom)
            return "Dossier créé."
        }
    }

    private func partager(_ f: FichierEspace, avec c: CollegueEspace) {
        lancer {
            try await modele.client!.partagerFichierEspace(f.id, personne: c.personneId, droit: "lecture")
            return "Partagé en lecture avec \(c.nomAffiche)."
        }
    }
}

private struct AJeter: Identifiable {
    let id: String
    let nom: String
    let dossier: Bool
}

private struct VersionsFichier: View {
    let modele: AppModele
    let fichier: FichierEspace
    let peutEcrire: Bool
    let enregistrer: (VersionFichier) -> Void
    let restaurer: (VersionFichier) -> Void
    @Environment(\.dismiss) private var fermer

    var body: some View {
        NavigationStack {
            List {
                Chargeur(modele: modele, cle: "versions-\(fichier.id)", charger: {
                    Lecture(valeur: try await modele.client!.versionsFichierEspace(fichier.id), horsLigne: false, horodatage: Date())
                }) { (versions: [VersionFichier], _) in
                    ForEach(versions) { v in
                        VStack(alignment: .leading, spacing: 4) {
                            Text("Version \(v.numero)" + (v.courante ? " (actuelle)" : "")).font(Academie.police(.headline))
                            Text("\(v.auteurNom) · \(Espaces.tailleLisible(v.taille))").font(Academie.police(.subheadline)).foregroundStyle(.secondary)
                            if v.etat == "disponible" {
                                HStack {
                                    Button("Enregistrer") { enregistrer(v) }
                                    if peutEcrire && !v.courante { Button("Revenir à cette version") { restaurer(v) } }
                                }
                                .buttonStyle(.borderless)
                            }
                        }
                    }
                }
            }
            .navigationTitle(fichier.nom)
            .toolbar { ToolbarItem(placement: .cancellationAction) { Button("Fermer") { fermer() } } }
        }
    }
}

private struct CorbeilleEspace: View {
    let modele: AppModele
    let espaceId: String
    let restaurer: (LigneCorbeille) -> Void
    @Environment(\.dismiss) private var fermer

    var body: some View {
        NavigationStack {
            List {
                Chargeur(modele: modele, cle: "corbeille-\(espaceId)", charger: {
                    Lecture(valeur: try await modele.client!.corbeilleEspace(espaceId), horsLigne: false, horodatage: Date())
                }) { (lignes: [LigneCorbeille], _) in
                    if lignes.isEmpty { Text("La corbeille est vide.") }
                    ForEach(lignes) { l in
                        VStack(alignment: .leading, spacing: 4) {
                            Text(l.nom + (l.genre == "dossier" ? "/" : "")).font(Academie.police(.headline))
                            Text("Effacé définitivement le \(String(l.purgeLe.prefix(10)))").font(Academie.police(.subheadline)).foregroundStyle(.secondary)
                            Button("Restaurer") { restaurer(l) }.buttonStyle(.borderless)
                        }
                    }
                }
                Text("Vider la corbeille se fait sur le site.").foregroundStyle(.secondary)
            }
            .navigationTitle("Corbeille")
            .toolbar { ToolbarItem(placement: .cancellationAction) { Button("Fermer") { fermer() } } }
        }
    }
}

private struct MembresEspace: View {
    let modele: AppModele
    let espaceId: String
    let agir: (String, @escaping @MainActor () async throws -> Void) -> Void
    let quitter: () -> Void
    @Environment(\.dismiss) private var fermer
    @State private var recherche = ""
    @State private var trouves: [CollegueEspace] = []
    @State private var role = "lecteur"
    @State private var erreur: String?
    @State private var confirmeDepart = false

    var body: some View {
        NavigationStack {
            Form {
                Chargeur(modele: modele, cle: "membres-\(espaceId)", charger: {
                    Lecture(valeur: try await modele.client!.detailEspace(espaceId), horsLigne: false, horodatage: Date())
                }) { (d: DetailEspace, _) in
                    let animateur = d.espace.role == "animateur"
                    Section("Membres") {
                        ForEach(d.membres) { m in
                            Text("\(m.nomAffiche) · \(m.role.capitalized)")
                                .swipeActions {
                                    if animateur {
                                        Button("Retirer", role: .destructive) {
                                            agir("\(m.nomAffiche) n'est plus membre.") {
                                                try await modele.client!.retirerMembreEspace(espaceId, personne: m.personneId)
                                            }
                                        }
                                    }
                                }
                        }
                    }
                    if animateur {
                        Section("Ajouter un collègue") {
                            TextField("Nom", text: $recherche).autocorrectionDisabled()
                            Picker("Rôle", selection: $role) {
                                Text("Lecteur").tag("lecteur")
                                Text("Contributeur").tag("contributeur")
                                Text("Animateur").tag("animateur")
                            }
                            Button("Chercher") { chercher() }.disabled(recherche.trimmingCharacters(in: .whitespaces).count < 2)
                            if let e = erreur { MessageErreur(texte: e) }
                            ForEach(trouves) { c in
                                Button("Ajouter \(c.nomAffiche)") {
                                    agir("\(c.nomAffiche) est membre.") {
                                        try await modele.client!.ajouterMembreEspace(espaceId, personne: c.personneId, role: role)
                                    }
                                }
                            }
                        }
                    }
                }
                Button("Quitter l'espace", role: .destructive) { confirmeDepart = true }
            }
            .navigationTitle("Membres")
            .toolbar { ToolbarItem(placement: .cancellationAction) { Button("Fermer") { fermer() } } }
            .confirmationDialog("Quitter l'espace ?", isPresented: $confirmeDepart) {
                Button("Quitter", role: .destructive) { quitter() }
            }
        }
    }

    private func chercher() {
        Task { @MainActor in
            do {
                trouves = try await modele.client!.colleguesEspace(recherche)
                erreur = trouves.isEmpty ? "Aucun collègue trouvé." : nil
            } catch ErreurApi.nonAuthentifie {
                modele.sessionPerdue()
            } catch {
                erreur = error.localizedDescription
            }
        }
    }
}

private struct PartageFichier: View {
    let modele: AppModele
    let fichier: FichierEspace
    let choisir: (CollegueEspace) -> Void
    @Environment(\.dismiss) private var fermer
    @State private var recherche = ""
    @State private var trouves: [CollegueEspace] = []
    @State private var erreur: String?

    var body: some View {
        NavigationStack {
            Form {
                TextField("Nom du collègue", text: $recherche).autocorrectionDisabled()
                Button("Chercher") { chercher() }.disabled(recherche.trimmingCharacters(in: .whitespaces).count < 2)
                if let e = erreur { MessageErreur(texte: e) }
                ForEach(trouves) { c in
                    Button("Partager en lecture avec \(c.nomAffiche)") { choisir(c) }
                }
            }
            .navigationTitle(fichier.nom)
            .toolbar { ToolbarItem(placement: .cancellationAction) { Button("Annuler") { fermer() } } }
        }
    }

    private func chercher() {
        Task { @MainActor in
            do {
                trouves = try await modele.client!.colleguesEspace(recherche)
                erreur = trouves.isEmpty ? "Aucun collègue trouvé." : nil
            } catch ErreurApi.nonAuthentifie {
                modele.sessionPerdue()
            } catch {
                erreur = error.localizedDescription
            }
        }
    }
}

let ecranEspaces = EcranDeclare(.espaces) { EcranEspaces(modele: $0.modele) }
#endif
