#if os(iOS)
import ScolIACore
import SwiftUI
import UIKit
import UniformTypeIdentifiers

/// Copies (reprographie), miroir de `Copies.kt` : demander, suivre, retirer ; pour la personne désignée, la file et « prête ».
struct VueCopies: View {
    let modele: AppModele
    @State private var version = 0
    @State private var message: String?
    @State private var erreur: String?
    @State private var ouverte: String?
    @State private var demander = false
    @State private var occupe = false

    var body: some View {
        if let m = message { Section { Text(m).accessibilityAddTraits(.updatesFrequently) } }
        if let e = erreur { Section { MessageErreur(texte: e) } }
        if let id = ouverte {
            detail(id)
        } else {
            Section {
                Button(demander ? "Fermer le formulaire" : "Demander des copies") { demander.toggle() }
            }
            if demander {
                FormulaireCopies(modele: modele, erreur: $erreur) { m in
                    message = m
                    demander = false
                    version += 1
                }
            }
            listes
        }
    }

    @ViewBuilder private var listes: some View {
        Chargeur(modele: modele, cle: "copies-mes#\(version)", charger: { Lecture(valeur: try await modele.client!.mesCopies(), horsLigne: false, horodatage: Date()) }) { l, _ in
            Text("Mes copies").font(.headline)
            if l.isEmpty { Text("Aucune demande de copies.").font(.subheadline) }
            ForEach(l) { x in ligne(x) }
        }
        Chargeur(modele: modele, cle: "copies-file#\(version)", charger: {
            let o = try await modele.client!.optionsCopies()
            let f = o.mesSites.isEmpty ? nil : try await modele.client!.fileCopies()
            return Lecture(valeur: f, horsLigne: false, horodatage: Date())
        }) { l, _ in
            if let l {
                Text("File d'impression de mon site").font(.headline)
                if l.isEmpty { Text("Rien à imprimer.").font(.subheadline) }
                ForEach(l) { x in ligne(x) }
            }
        }
    }

    private func ligne(_ x: LigneCopies) -> some View {
        Button { ouverte = x.demandeId; message = nil; erreur = nil } label: {
            Ligne(titre: "\(x.numero) · \(CopiesRepro.libelleEtat(x.etat))", detail: CopiesRepro.detail(x))
        }.buttonStyle(.plain)
    }

    @ViewBuilder private func detail(_ id: String) -> some View {
        Section { Button("Retour aux copies") { ouverte = nil } }
        Chargeur(modele: modele, cle: "copie-\(id)#\(version)", charger: { Lecture(valeur: try await modele.client!.detailCopies(id), horsLigne: false, horodatage: Date()) }) { d, _ in
            Ligne(titre: "\(d.numero) · \(CopiesRepro.libelleEtat(d.etat))", detail: d.objet ?? "")
            Text("\(d.copiesTotal) copie(s) \(d.format.uppercased()) · pour le \(d.pourLe)" + (d.retraitLieu.map { " · retrait : \($0)" } ?? ""))
            if let c = d.consigne { Text("Consigne : \(c)") }
            ForEach(d.documents) { f in Text("\(f.nom) (\(f.pages) page(s))") }
            if d.gestes.contains("retiree") {
                Button("J'ai retiré mes copies") { agir("Retrait noté.") { try await modele.client!.copiesRetiree(id) } }.disabled(occupe)
            }
            if d.gestes.contains("prete") {
                Button("Prête") { agir("Prête : le demandeur est prévenu.") { try await modele.client!.copiesPrete(id) } }.disabled(occupe)
            }
            if d.gestes.contains("annuler") {
                Button("Annuler la demande", role: .destructive) { agir("Demande annulée.") { try await modele.client!.copiesAnnuler(id) } }.disabled(occupe)
            }
        }
    }

    private func agir(_ succes: String, _ bloc: @escaping () async throws -> Void) {
        occupe = true
        erreur = nil
        Task { @MainActor in
            do { try await bloc(); message = succes }
            catch ErreurApi.nonAuthentifie { modele.sessionPerdue() }
            catch ErreurApi.appliTropAncienne(let m) { modele.miseAJourRequise = m }
            catch ErreurApi.horsLigne { erreur = Demandes.messageCoupure }
            catch { erreur = error.localizedDescription }
            version += 1
            occupe = false
        }
    }
}

private struct FormulaireCopies: View {
    let modele: AppModele
    @Binding var erreur: String?
    let envoyee: (String) -> Void
    @State private var fichiers: [FichierCopies] = []
    @State private var objet = ""
    @State private var pourLe = Date()
    @State private var exemplaires = ""
    @State private var couleur = false
    @State private var rectoVerso = true
    @State private var agrafage = false
    @State private var choisies: Set<String> = []
    @State private var choixFichier = false
    @State private var envoi = false

    var body: some View {
        Chargeur(modele: modele, cle: "copies-options", charger: { Lecture(valeur: try await modele.client!.optionsCopies(), horsLigne: false, horodatage: Date()) }) { o, _ in
            Button(envoi ? "Envoi…" : "Ajouter un fichier ou une photo") { choixFichier = true }
                .disabled(envoi)
                .fileImporter(isPresented: $choixFichier, allowedContentTypes: [.pdf, .image]) { r in
                    if case .success(let url) = r { Task { await deposer(url) } }
                }
            ForEach(fichiers) { f in Text("\(f.nom) · \(f.pages) page(s)") }
            TextField("Titre", text: $objet)
            DatePicker("Pour le", selection: $pourLe, displayedComponents: .date)
            ForEach(o.cibles, id: \.cle) { c in
                Toggle("\(c.libelle) (\(c.effectif))", isOn: Binding(
                    get: { choisies.contains(c.cle) },
                    set: { if $0 { choisies.insert(c.cle) } else { choisies.remove(c.cle) } }))
            }
            if choisies.isEmpty { TextField("Nombre d'exemplaires", text: $exemplaires).keyboardType(.numberPad) }
            Toggle("En couleur", isOn: $couleur)
            Toggle("Recto-verso", isOn: $rectoVerso)
            Toggle("Agrafer", isOn: $agrafage)
            Button("Envoyer la demande") { envoyer(o) }.disabled(envoi)
        }
    }

    @MainActor
    private func deposer(_ url: URL) async {
        let acces = url.startAccessingSecurityScopedResource()
        defer { if acces { url.stopAccessingSecurityScopedResource() } }
        erreur = nil
        guard var octets = try? Data(contentsOf: url) else { erreur = "Ce fichier n'a pas pu être lu."; return }
        var nom = url.lastPathComponent
        // Une photo HEIC ou autre est convertie en JPEG : le serveur n'accepte que PDF, JPEG et PNG.
        if url.pathExtension.lowercased() != "pdf", let image = UIImage(data: octets), let jpeg = image.jpegData(compressionQuality: 0.85) {
            octets = jpeg
            nom = url.deletingPathExtension().lastPathComponent + ".jpg"
        }
        if octets.count > CopiesRepro.tailleMax { erreur = "Ce fichier dépasse 10 Mo : envoyez-le depuis le site."; return }
        envoi = true
        defer { envoi = false }
        do { fichiers.append(try await modele.client!.deposerFichierCopies(nom: nom, octets: octets)) }
        catch ErreurApi.nonAuthentifie { modele.sessionPerdue() }
        catch ErreurApi.horsLigne { erreur = Demandes.messageCoupure }
        catch { erreur = error.localizedDescription }
    }

    private func envoyer(_ o: OptionsCopies) {
        let cibles = o.cibles.filter { choisies.contains($0.cle) }
            .map { CibleCopiesEnvoi(classeId: $0.classeId, groupeId: $0.groupeId, exemplaires: max($0.effectif, 1)) }
        let f = DateFormatter()
        f.locale = Locale(identifier: "en_US_POSIX")
        f.dateFormat = "yyyy-MM-dd"
        switch CopiesRepro.composer(siteId: o.sites.first?.siteId, objet: objet, fichiers: fichiers, pourLe: f.string(from: pourLe),
                                    cibles: cibles, exemplaires: exemplaires, couleur: couleur, rectoVerso: rectoVerso, agrafage: agrafage) {
        case .failure(let e):
            erreur = e.message
        case .success(let depot):
            envoi = true
            erreur = nil
            Task { @MainActor in
                defer { envoi = false }
                do {
                    let r = try await modele.client!.demanderCopies(depot)
                    fichiers = []
                    objet = ""
                    envoyee("Demande \(r.numero) envoyée" + (r.validationRequise ? " : la direction doit la valider." : "."))
                }
                catch ErreurApi.nonAuthentifie { modele.sessionPerdue() }
                catch ErreurApi.horsLigne { erreur = Demandes.messageCoupure }
                catch { erreur = error.localizedDescription }
            }
        }
    }
}
#endif
