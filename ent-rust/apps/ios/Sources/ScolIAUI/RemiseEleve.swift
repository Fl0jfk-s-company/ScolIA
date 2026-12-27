#if os(iOS)
import ScolIACore
import SwiftUI

private func direct<T>(_ v: T) -> Lecture<T> { Lecture(valeur: v, horsLigne: false, horodatage: Date()) }

let ecranRemiseEleve = EcranDeclare(.remiseEleve) { EcranRemiseEleve(modele: $0.modele) }

/// Accueil, remise d'un élève à une personne (socle 14, AC2), miroir de `RemiseEleve.kt` : chercher l'élève, voir qui peut le
/// prendre aujourd'hui (règle du socle 4 jugée par le serveur, interdictions sans motif), choisir la personne et le motif,
/// confirmer que la pièce d'identité a été vue. Un refus du serveur s'affiche tel quel. Lecture directe, aucune copie hors ligne.
struct EcranRemiseEleve: View {
    let modele: AppModele
    @State private var saisie = ""
    @State private var terme = ""
    @State private var decalage = 0
    @State private var info: String?
    @State private var eleve: EleveLigne?

    var body: some View {
        List {
            if let i = info { Section { Text(i).accessibilityAddTraits(.updatesFrequently) } }
            Section {
                NavigationLink("Vérifier une carte de retrait") { EcranCarteRetrait(modele: modele) }
            }
            Section {
                Text("Cherchez l'élève : le serveur vous dit qui peut le prendre aujourd'hui.").font(Academie.police(.subheadline))
                TextField("Nom ou prénom", text: $saisie)
                    .textInputAutocapitalization(.words)
                    .autocorrectionDisabled()
                if !FicheEleve.termeRecevable(saisie) { Text("Au moins deux caractères.").font(Academie.police(.caption)).foregroundStyle(.red) }
                Button("Rechercher") {
                    if FicheEleve.termeRecevable(saisie) { terme = saisie.trimmingCharacters(in: .whitespaces); decalage = 0 }
                }
            }
            Chargeur(modele: modele, cle: "remise-eleves|\(terme)|\(decalage)", charger: {
                do { return direct(try await modele.client!.listerEleves(terme, decalage: decalage)) }
                catch ErreurApi.interdit { return direct(EleveListe()) }
            }) { l, _ in
                Text(FicheEleve.resume(l)).font(Academie.police(.subheadline))
                ForEach(l.eleves) { e in
                    Button { info = nil; eleve = e } label: { Ligne(titre: FicheEleve.nomComplet(e), detail: e.classe) }
                }
                HStack {
                    if l.decalage > 0 { Button("Précédents") { decalage = max(0, decalage - FicheEleve.page) } }
                    if FicheEleve.encore(l) { Button("Suivants") { decalage += FicheEleve.page } }
                }
                .buttonStyle(.bordered)
            }
        }
        .navigationTitle("Remise d'un élève")
        .masqueSiCapture()
        .sheet(item: $eleve) { e in
            NavigationStack {
                RemiseUnEleve(modele: modele, eleve: e) { texte in info = texte; eleve = nil }
                    .toolbar { ToolbarItem(placement: .cancellationAction) { Button("Fermer") { eleve = nil } } }
            }
        }
    }
}

private struct RemiseUnEleve: View {
    let modele: AppModele
    let eleve: EleveLigne
    let fait: (String) -> Void
    // Choix en mémoire seulement.
    @State private var choisie: PersonneRemise?
    @State private var motif = RemiseEleve.motifs[0]
    @State private var pieceVue = false
    @State private var tente = false
    @State private var confirmer = false
    @State private var envoi = false
    @State private var erreur: String?

    private var nomEleve: String { FicheEleve.nomComplet(eleve) }

    var body: some View {
        Form {
            if let e = erreur { Section { MessageErreur(texte: e) } }
            Chargeur(modele: modele, cle: "remise-\(eleve.id)", charger: {
                // 403 et 404 : même message, sans dire si l'élève existe ni pourquoi il est caché.
                do { return direct(Optional(try await modele.client!.personnesPourRemise(eleve.id))) }
                catch ErreurApi.interdit { return direct(Optional<PersonnesPourRemise>.none) }
                catch ErreurApi.introuvable { return direct(Optional<PersonnesPourRemise>.none) }
            }) { p, _ in
                if let p {
                    if let b = RemiseEleve.messageBlocage(p) { Section { Text(b).font(Academie.police(.headline)) } }
                    if let interdites = p.interdites, !interdites.isEmpty {
                        Section("Ne pas remettre à") {
                            ForEach(interdites, id: \.personneId) { Ligne(titre: RemiseEleve.nomComplet($0), detail: "Prévenir la direction") }
                        }
                    }
                    if RemiseEleve.remisePossible(p) {
                        Section("Peut prendre l'élève aujourd'hui") {
                            ForEach(p.autorisees ?? [], id: \.personneId) { a in
                                Button { choisie = a } label: {
                                    HStack {
                                        Ligne(titre: RemiseEleve.nomComplet(a), detail: RemiseEleve.detailPersonne(a))
                                        Spacer()
                                        if choisie == a { Image(systemName: "checkmark").accessibilityLabel("Choisie") }
                                    }
                                }
                            }
                        }
                        Section("Motif") {
                            Picker("Motif", selection: $motif) {
                                ForEach(RemiseEleve.motifs, id: \.self) { Text(RemiseEleve.libelleMotif($0)).tag($0) }
                            }
                        }
                        Section {
                            Toggle("Pièce d'identité vue", isOn: $pieceVue)
                            Text(RemiseEleve.messagePiece).font(Academie.police(.footnote))
                            if tente && choisie == nil { Text("Choisissez la personne.").font(Academie.police(.footnote)).foregroundStyle(.red) }
                            if tente && !pieceVue { Text("Indiquez que la pièce d'identité a été vue.").font(Academie.police(.footnote)).foregroundStyle(.red) }
                            Button("Remettre l'élève") {
                                tente = true
                                erreur = nil
                                if RemiseEleve.corps(eleveId: eleve.id, personneId: choisie?.personneId, motif: motif, pieceVue: pieceVue) != nil { confirmer = true }
                            }.disabled(envoi)
                        }
                    }
                } else {
                    Text("Information non disponible.")
                }
            }
        }
        .navigationTitle(nomEleve)
        .navigationBarTitleDisplayMode(.inline)
        .masqueSiCapture()
        .confirmationDialog(choisie.map { RemiseEleve.questionRemise(nomEleve, $0, motif) } ?? "", isPresented: $confirmer, titleVisibility: .visible) {
            Button("Remettre") { Task { await remettre() } }
            Button("Annuler", role: .cancel) {}
        } message: {
            Text("La remise est enregistrée avec votre nom et l'heure du serveur. Une remise hors fin de journée est une sortie anticipée : l'appel du jour la voit et les responsables sont prévenus.")
        }
    }

    @MainActor
    private func remettre() async {
        guard let personne = choisie,
              let corps = RemiseEleve.corps(eleveId: eleve.id, personneId: personne.personneId, motif: motif, pieceVue: pieceVue) else { return }
        envoi = true
        erreur = nil
        defer { envoi = false }
        do {
            _ = try await modele.cles.executer(RemiseEleve.intention(corps)) { (k: String) in try await modele.client!.remettreEleve(corps, cle: k) }
            fait(RemiseEleve.infoRemise(nomEleve, personne, motif))
        } catch ErreurApi.nonAuthentifie {
            modele.sessionPerdue()
        } catch ErreurApi.appliTropAncienne(let m) {
            modele.miseAJourRequise = m
        } catch ErreurApi.horsLigne {
            erreur = RemiseEleve.messageCoupure
        } catch {
            // Refus tracé par le serveur (« ne pas remettre l'élève à cette personne… ») : message tel quel.
            erreur = error.localizedDescription
        }
    }
}
#endif
