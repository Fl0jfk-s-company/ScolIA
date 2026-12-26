package fr.scolia.mobile.app.ecrans

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.Card
import androidx.compose.material3.Checkbox
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.RadioButton
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.unit.dp
import fr.scolia.mobile.app.AppModele
import fr.scolia.mobile.app.ui.Chargeur
import fr.scolia.mobile.app.ui.DIALOGUE_SECURISE
import fr.scolia.mobile.app.ui.MessageErreur
import fr.scolia.mobile.app.ui.MiseAJour
import fr.scolia.mobile.app.ui.Titre
import fr.scolia.mobile.core.Chemins
import fr.scolia.mobile.core.DroitsDonnees
import fr.scolia.mobile.core.ErreurApi
import fr.scolia.mobile.core.EtatConnexion
import fr.scolia.mobile.core.Lecture
import fr.scolia.mobile.core.PourQui
import fr.scolia.mobile.core.Profil
import fr.scolia.mobile.core.deposerDemandeDroits
import fr.scolia.mobile.core.mesDemandesDroits
import kotlinx.coroutines.launch

/** Déclaration de l'écran « Mes droits sur mes données » (une ligne dans [RegistreEcrans]). */
val ecranDroitsDonnees = EcranDeclare(DroitsDonnees.MODULE) { m, c, _ -> EcranDroitsDonnees(m, c) }

// Famille et élève : suivre mes demandes RGPD et en déposer une (accès, rectification, effacement…). Le serveur juge la qualité et le
// lien, son refus est dit en une phrase neutre ; aucune donnée personnelle n'est affichée ici. Rien en cache hors ligne.

@Composable
fun EcranDroitsDonnees(modele: AppModele, c: EtatConnexion.Connecte) {
    val portee = rememberCoroutineScope()
    var pour by remember { mutableStateOf<PourQui?>(null) }
    var droits by remember { mutableStateOf(setOf<String>()) }
    var perimetre by remember { mutableStateOf("") }
    var tente by remember { mutableStateOf(false) }
    var confirmer by remember { mutableStateOf(false) }
    var envoi by remember { mutableStateOf(false) }
    var erreur by remember { mutableStateOf<String?>(null) }
    var depose by remember { mutableStateOf<String?>(null) }

    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Titre("Mes droits sur mes données")
        Chargeur("droits-donnees", modele::sessionPerdue, {
            val enfants = if (c.espace.profil == Profil.FAMILLE) {
                modele.lecteur!!.lire(Chemins.ENFANTS, Chemins.listeEnfants).valeur.map { it.id to it.prenom }
            } else emptyList()
            Lecture(Pair(DroitsDonnees.trier(modele.client!!.mesDemandesDroits()), enfants), false, System.currentTimeMillis())
        }) { (demandes, enfants), recharger ->
            val choix = if (c.espace.profil == Profil.ELEVE) DroitsDonnees.pourQuiEleve(c.me.eleveId) else DroitsDonnees.pourQuiFamille(enfants)
            val choisi = choix.firstOrNull { it.qualite == pour?.qualite && it.sujetId == pour?.sujetId } ?: choix.singleOrNull()

            fun deposer() {
                val p = choisi ?: return
                val corps = DroitsDonnees.corps(p, droits, perimetre)
                envoi = true
                portee.launch {
                    erreur = null
                    try {
                        val r = modele.cles.executer(DroitsDonnees.intention(corps), DroitsDonnees.FAMILLE_INTENTION) { k -> modele.client!!.deposerDemandeDroits(corps, k) }
                        depose = DroitsDonnees.libelleDeposee(r)
                        droits = emptySet()
                        perimetre = ""
                        tente = false
                        confirmer = false
                        recharger()
                    } catch (e: ErreurApi.NonAuthentifie) {
                        modele.sessionPerdue()
                    } catch (e: ErreurApi.AppliTropAncienne) {
                        MiseAJour.exiger(e.message)
                    } catch (e: ErreurApi.Interdit) {
                        erreur = DroitsDonnees.REFUS
                    } catch (e: kotlinx.coroutines.CancellationException) {
                        throw e
                    } catch (e: Exception) {
                        erreur = e.message ?: "L'envoi n'a pas abouti."
                    } finally {
                        envoi = false
                    }
                }
            }

            depose?.let { Text(it, style = MaterialTheme.typography.titleMedium, modifier = Modifier.testTag("droits-deposee")) }
            Text("Mes demandes", style = MaterialTheme.typography.titleMedium)
            if (demandes.isEmpty()) Text(DroitsDonnees.AUCUNE, Modifier.testTag("droits-vide"))
            demandes.forEach { d ->
                Card(Modifier.fillMaxWidth().testTag("demande-${d.id}")) {
                    Column(Modifier.padding(12.dp), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                        Text(DroitsDonnees.titre(d), style = MaterialTheme.typography.titleSmall)
                        Text(DroitsDonnees.detail(d), style = MaterialTheme.typography.bodySmall)
                        if (d.avancement.isNotBlank()) Text(d.avancement)
                        d.reponseResume?.takeIf { it.isNotBlank() }?.let { Text(it, style = MaterialTheme.typography.bodyMedium) }
                    }
                }
            }

            Text("Nouvelle demande", style = MaterialTheme.typography.titleMedium)
            Text("Pour qui ?")
            choix.forEach { p ->
                val coche = choisi?.qualite == p.qualite && choisi.sujetId == p.sujetId
                Row(
                    Modifier.fillMaxWidth().heightIn(min = 48.dp).selectable(coche, role = Role.RadioButton) { pour = p; depose = null },
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    RadioButton(selected = coche, onClick = null)
                    Text(p.libelle, Modifier.padding(start = 8.dp))
                }
            }
            Text("Quels droits ?")
            DroitsDonnees.DROITS.forEach { (code, libelle) ->
                Row(
                    Modifier.fillMaxWidth().heightIn(min = 48.dp).selectable(code in droits, role = Role.Checkbox) { droits = if (code in droits) droits - code else droits + code; depose = null },
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Checkbox(checked = code in droits, onCheckedChange = null)
                    Text(libelle, Modifier.padding(start = 8.dp))
                }
            }
            OutlinedTextField(
                perimetre, { perimetre = it.take(DroitsDonnees.PERIMETRE_MAX) }, label = { Text("Précision (facultatif)") }, minLines = 2,
                modifier = Modifier.fillMaxWidth().testTag("droits-precision"),
            )
            Text(DroitsDonnees.MENTION, style = MaterialTheme.typography.bodySmall)
            val erreurSaisie = DroitsDonnees.erreur(droits)
            if (tente && erreurSaisie != null) Text(erreurSaisie, color = MaterialTheme.colorScheme.error)
            MessageErreur(erreur)
            Button(
                enabled = !envoi && choisi != null,
                onClick = { tente = true; if (erreurSaisie == null) { erreur = null; confirmer = true } },
                modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("droits-deposer"),
            ) { Text("Déposer la demande") }

            if (confirmer && choisi != null) {
                AlertDialog(
                    properties = DIALOGUE_SECURISE,
                    onDismissRequest = { if (!envoi) confirmer = false },
                    title = { Text("Déposer cette demande ?") },
                    text = {
                        Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
                            Text(choisi.libelle, style = MaterialTheme.typography.titleSmall)
                            Text(DroitsDonnees.DROITS.filter { it.first in droits }.joinToString(", ") { it.second })
                            MessageErreur(erreur)
                        }
                    },
                    confirmButton = { TextButton(enabled = !envoi, modifier = Modifier.testTag("droits-confirmer"), onClick = { deposer() }) { Text("Déposer") } },
                    dismissButton = { TextButton(enabled = !envoi, onClick = { confirmer = false }) { Text("Retour") } },
                )
            }
        }
    }
}
