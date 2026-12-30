#if os(iOS)
import ScolIACore
import SwiftUI

let ecranDroitsDonnees = EcranDeclare(.droitsDonnees) { EcranDroitsDonnees(modele: $0.modele, me: $0.me, espace: $0.espace) }

private func direct<T>(_ v: T) -> Lecture<T> { Lecture(valeur: v, horsLigne: false, horodatage: Date()) }

// Famille et élève : suivre mes demandes RGPD et en déposer une, miroir de `DroitsDonnees.kt` (Android). Le serveur juge la qualité et
// le lien, son refus est dit en une phrase neutre ; aucune donnée personnelle n'est affichée ici. Rien en cache hors ligne.

struct EcranDroitsDonnees: View {
    let modele: AppModele
    let me: Me
    let espace: Espace
    @State private var pour: PourQui?
    @State private var droits = Set<String>()
    @State private var perimetre = ""
    @State private var tente = false
    @State private var confirmer = false
    @State private var envoi = false
    @State private var erreur: String?
    @State private var depose: String?

    var body: some View {
        List {
            Chargeur(modele: modele, cle: "droits-donnees", charger: {
                var enfants: [(id: String, prenom: String)] = []
                if espace.profil == .famille {
                    enfants = try await modele.lecteur!.lire(Chemins.enfants, [EnfantFamille].self).valeur.map { (id: $0.id, prenom: $0.prenom) }
                }
                let demandes = DroitsDonnees.trier(try await modele.client!.mesDemandesDroits())
                return direct(DemandesEtEnfants(demandes: demandes, enfants: enfants))
            }) { lues, recharger in
                let choix = espace.profil == .eleve ? DroitsDonnees.pourQuiEleve(me.eleveId) : DroitsDonnees.pourQuiFamille(lues.enfants)
                let choisi = choix.first { $0.id == pour?.id } ?? (choix.count == 1 ? choix.first : nil)
                let erreurSaisie = DroitsDonnees.erreur(droits)
                if let d = depose { Section { Text(d).font(Academie.police(.headline)) } }
                Section("Mes demandes") {
                    if lues.demandes.isEmpty { Text(DroitsDonnees.aucune) }
                    ForEach(lues.demandes) { d in
                        VStack(alignment: .leading, spacing: 2) {
                            Text(DroitsDonnees.titre(d)).font(Academie.police(.headline))
                            Text(DroitsDonnees.detail(d)).font(Academie.police(.footnote)).foregroundStyle(.secondary)
                            if !d.avancement.isEmpty { Text(d.avancement) }
                            if let r = d.reponseResume, !r.isEmpty { Text(r).font(Academie.police(.callout)) }
                        }
                        .accessibilityElement(children: .combine)
                    }
                }
                Section("Nouvelle demande : pour qui ?") {
                    ForEach(choix) { p in
                        Button { pour = p; depose = nil } label: {
                            HStack {
                                Image(systemName: choisi?.id == p.id ? "largecircle.fill.circle" : "circle").accessibilityLabel(choisi?.id == p.id ? "choisi" : "non choisi")
                                Text(p.libelle)
                            }
                        }
                        .foregroundStyle(.primary)
                        .accessibilityAddTraits(choisi?.id == p.id ? .isSelected : [])
                    }
                }
                Section("Quels droits ?") {
                    ForEach(DroitsDonnees.droits, id: \.code) { d in
                        Button {
                            if droits.contains(d.code) { droits.remove(d.code) } else { droits.insert(d.code) }
                            depose = nil
                        } label: {
                            HStack {
                                Image(systemName: droits.contains(d.code) ? "checkmark.square.fill" : "square")
                                Text(d.libelle)
                            }
                        }
                        .foregroundStyle(.primary)
                        .accessibilityAddTraits(droits.contains(d.code) ? .isSelected : [])
                    }
                }
                Section {
                    TextField("Précision (facultatif)", text: $perimetre, axis: .vertical).lineLimit(2...6)
                        .onChange(of: perimetre) { _, v in if v.count > DroitsDonnees.perimetreMax { perimetre = String(v.prefix(DroitsDonnees.perimetreMax)) } }
                    Text(DroitsDonnees.mention).font(Academie.police(.footnote))
                    if tente, let e = erreurSaisie { Text(e).foregroundStyle(.red) }
                    if let e = erreur { MessageErreur(texte: e) }
                    Button("Déposer la demande") { tente = true; if erreurSaisie == nil { erreur = nil; confirmer = true } }
                        .disabled(envoi || choisi == nil)
                        .confirmationDialog("Déposer cette demande ?", isPresented: $confirmer, titleVisibility: .visible) {
                            Button("Déposer") { if let p = choisi { Task { await deposer(p, recharger) } } }
                        } message: {
                            Text((choisi.map { [$0.libelle] } ?? []).joined() + "\n" + DroitsDonnees.droits.filter { droits.contains($0.code) }.map(\.libelle).joined(separator: ", "))
                        }
                }
            }
        }
        .navigationTitle("Mes droits sur mes données")
        .masqueSiCapture()
    }

    @MainActor
    private func deposer(_ p: PourQui, _ recharger: () -> Void) async {
        let corps = DroitsDonnees.corps(p, droits, perimetre)
        envoi = true
        erreur = nil
        defer { envoi = false }
        do {
            let r = try await modele.cles.executer(DroitsDonnees.intention(corps), famille: DroitsDonnees.familleIntention) { (k: String) async throws -> DemandeDeposee in
                try await modele.client!.deposerDemandeDroits(corps, cle: k)
            }
            depose = DroitsDonnees.libelleDeposee(r)
            droits = []
            perimetre = ""
            tente = false
            recharger()
        } catch ErreurApi.nonAuthentifie {
            modele.sessionPerdue()
        } catch ErreurApi.appliTropAncienne(let m) {
            modele.miseAJourRequise = m
        } catch ErreurApi.interdit {
            erreur = DroitsDonnees.refus
        } catch {
            erreur = error.localizedDescription
        }
    }
}

private struct DemandesEtEnfants {
    let demandes: [SuiviDemandeDroits]
    let enfants: [(id: String, prenom: String)]
}
#endif
