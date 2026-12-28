#if os(iOS)
import ScolIACore
import SwiftUI

private func direct<T>(_ v: T) -> Lecture<T> { Lecture(valeur: v, horsLigne: false, horodatage: Date()) }

let ecranAppelParent = EcranDeclare(.appelParent) { EcranAppelParent(modele: $0.modele) }

/// Accueil (socle 14, AC8), miroir de `ecrans/AppelParent.kt` : chercher l'élève, noter qui appelle, enregistrer l'absence.
struct EcranAppelParent: View {
    let modele: AppModele
    @State private var saisie = ""
    @State private var terme = ""
    @State private var info: String?
    @State private var eleve: EleveLigne?

    var body: some View {
        List {
            if let i = info { Section { Text(i).accessibilityAddTraits(.updatesFrequently) } }
            Section {
                TextField("Nom ou prénom de l'élève", text: $saisie).autocorrectionDisabled()
                Button("Rechercher") {
                    let t = saisie.trimmingCharacters(in: .whitespaces)
                    if t.count >= 2 { terme = t }
                }
            }
            if !terme.isEmpty {
                Chargeur(modele: modele, cle: "appel-parent|\(terme)", charger: {
                    do { return direct(try await modele.client!.listerEleves(terme)) }
                    catch ErreurApi.interdit { return direct(EleveListe()) }
                }) { l, _ in
                    Text(FicheEleve.resume(l)).font(.subheadline)
                    ForEach(l.eleves) { e in
                        Button { info = nil; eleve = e } label: { Ligne(titre: FicheEleve.nomComplet(e), detail: e.classe) }
                    }
                }
            }
        }
        .navigationTitle("Appel d'un parent")
        .masqueSiCapture()
        .sheet(item: $eleve) { e in
            NavigationStack {
                SaisieAppelParent(modele: modele, eleve: e) { texte in info = texte; eleve = nil }
                    .toolbar { ToolbarItem(placement: .cancellationAction) { Button("Fermer") { eleve = nil } } }
            }
        }
    }
}

private struct SaisieAppelParent: View {
    let modele: AppModele
    let eleve: EleveLigne
    let fait: (String) -> Void
    @State private var nom = ""
    @State private var qualite = ""
    @State private var debutJour = SaisieAppelParent.aujourdhui()
    @State private var finJour = ""
    @State private var debutHeure = ""
    @State private var finHeure = ""
    @State private var motif = ""
    @State private var commentaire = ""
    @State private var envoi = false
    @State private var erreur: String?

    private static func aujourdhui() -> String {
        let f = DateFormatter()
        f.locale = Locale(identifier: "en_US_POSIX")
        f.timeZone = TimeZone(identifier: "Europe/Paris")
        f.dateFormat = "yyyy-MM-dd"
        return f.string(from: Date())
    }

    var body: some View {
        Form {
            // La situation est une aide : son échec (403 compris) n'empêche pas d'enregistrer l'appel.
            Chargeur(modele: modele, cle: "appel-parent-situation-\(eleve.id)", charger: {
                do { return direct(Optional(try await modele.client!.situationAccueil(eleve.id))) }
                catch ErreurApi.interdit { return direct(Optional<SituationAccueilEleve>.none) }
                catch ErreurApi.introuvable { return direct(Optional<SituationAccueilEleve>.none) }
            }) { s, _ in
                if let s { ForEach(AppelParent.etats(s), id: \.self) { Text($0) } }
            }
            Section("Qui appelle") {
                TextField("Nom de la personne qui appelle", text: $nom)
                TextField("Qualité (mère, père, tuteur…)", text: $qualite)
            }
            Section("Période") {
                TextField("Premier jour (AAAA-MM-JJ)", text: $debutJour)
                TextField("Dernier jour (vide : un seul jour)", text: $finJour)
                TextField("À partir de (HH:MM, facultatif)", text: $debutHeure)
                TextField("Jusqu'à (HH:MM, facultatif)", text: $finHeure)
            }
            Chargeur(modele: modele, cle: "appel-parent-motifs", charger: {
                direct(AppelParent.motifsProposes(try await modele.client!.motifsAccueil()))
            }) { motifs, _ in
                Picker("Motif", selection: $motif) {
                    Text("Choisir").tag("")
                    ForEach(motifs, id: \.code) { Text($0.libelle).tag($0.code) }
                }
            }
            Section {
                TextField("Commentaire (facultatif)", text: $commentaire)
                if let e = erreur { MessageErreur(texte: e) }
                Button("Enregistrer l'absence") { Task { await enregistrer() } }.disabled(envoi)
            }
        }
        .navigationTitle(FicheEleve.nomComplet(eleve))
        .navigationBarTitleDisplayMode(.inline)
        .masqueSiCapture()
    }

    @MainActor
    private func enregistrer() async {
        erreur = AppelParent.erreur(debutJour: debutJour, finJour: finJour, debutHeure: debutHeure, finHeure: finHeure, motif: motif, nom: nom, commentaire: commentaire)
        guard let corps = AppelParent.corps(eleveId: eleve.id, debutJour: debutJour, finJour: finJour, debutHeure: debutHeure, finHeure: finHeure, motif: motif, nom: nom, qualite: qualite, commentaire: commentaire) else { return }
        envoi = true
        defer { envoi = false }
        do {
            _ = try await modele.cles.executer(AppelParent.intention(corps)) { (k: String) in try await modele.client!.declarerAbsenceAccueil(corps, cle: k) }
            fait("Absence de \(FicheEleve.nomComplet(eleve)) enregistrée : elle sera rapprochée de l'appel.")
        } catch ErreurApi.nonAuthentifie {
            modele.sessionPerdue()
        } catch ErreurApi.appliTropAncienne(let m) {
            modele.miseAJourRequise = m
        } catch ErreurApi.horsLigne {
            erreur = AppelParent.messageCoupure
        } catch {
            erreur = error.localizedDescription
        }
    }
}
#endif
