package fr.scolia.mobile.app.ecrans

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.Checkbox
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.RadioButton
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.dp
import fr.scolia.mobile.app.AppModele
import fr.scolia.mobile.app.ui.Chargeur
import fr.scolia.mobile.app.ui.DIALOGUE_SECURISE
import fr.scolia.mobile.app.ui.Ligne
import fr.scolia.mobile.app.ui.MessageErreur
import fr.scolia.mobile.app.ui.MiseAJour
import fr.scolia.mobile.app.ui.Titre
import fr.scolia.mobile.app.ui.dateFr
import fr.scolia.mobile.core.DemandeFamille
import fr.scolia.mobile.core.DemandesFamille
import fr.scolia.mobile.core.EnfantFamille
import fr.scolia.mobile.core.ErreurApi
import fr.scolia.mobile.core.Lecture
import fr.scolia.mobile.core.SaisieChangement
import fr.scolia.mobile.core.deposerDemandeFamille
import fr.scolia.mobile.core.mesDemandesFamille
import fr.scolia.mobile.core.retirerDemandeFamille
import kotlinx.coroutines.launch

/** Déclaration de l'écran « Signaler un changement » (une ligne dans [RegistreEcrans]). */
val ecranDemandesFamille = EcranDeclare(DemandesFamille.MODULE) { m, _, _ -> EcranDemandesFamille(m) }

/**
 * Famille : signaler un changement au secrétariat (socle 4, A7) et suivre ses demandes. Lecture directe, rien sur l'appareil,
 * saisie en mémoire seulement ; envoi et retrait confirmés.
 */
@Composable
fun EcranDemandesFamille(modele: AppModele) {
    val client = modele.client!!
    var version by remember { mutableIntStateOf(0) }
    // Le formulaire n'est vidé qu'après un succès : après une coupure, la saisie reste pour un nouvel essai (même clé).
    var envois by remember { mutableIntStateOf(0) }
    var info by remember { mutableStateOf<String?>(null) }
    var erreur by remember { mutableStateOf<String?>(null) }
    var envoi by remember { mutableStateOf(false) }
    var aRetirer by remember { mutableStateOf<DemandeFamille?>(null) }
    val portee = rememberCoroutineScope()

    fun agir(message: String, action: suspend () -> Unit) {
        envoi = true
        erreur = null
        info = null
        portee.launch {
            try {
                action()
                info = message
                version++
                envois++
            } catch (x: kotlinx.coroutines.CancellationException) {
                throw x
            } catch (x: ErreurApi.NonAuthentifie) {
                modele.sessionPerdue()
            } catch (x: ErreurApi.AppliTropAncienne) {
                MiseAJour.exiger(x.message)
            } catch (x: ErreurApi.HorsLigne) {
                erreur = "Pas de réseau : la demande n'est peut-être pas partie. Vérifiez « Mes demandes » avant de la renvoyer."
                version++
            } catch (x: Exception) {
                erreur = x.message
            } finally {
                envoi = false
            }
        }
    }

    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Titre("Signaler un changement")
        Text(DemandesFamille.MENTION_VERIFICATION, style = MaterialTheme.typography.bodyMedium)
        info?.let { Text(it, Modifier.testTag("changement-info")) }
        MessageErreur(erreur)
        AvecEnfants(modele) { enfant ->
            key(enfant.id, envois) {
                FormulaireChangement(enfant, envoi) { corps ->
                    agir("Demande envoyée au secrétariat.") {
                        modele.cles.executer(DemandesFamille.intention(corps)) { k -> client.deposerDemandeFamille(corps, k) }
                    }
                }
            }
        }
        Titre("Mes demandes")
        Chargeur("changements-$version", modele::sessionPerdue, {
            Lecture(client.mesDemandesFamille(), false, System.currentTimeMillis())
        }) { demandes, _ ->
            if (demandes.isEmpty()) Text("Aucune demande.")
            demandes.forEach { d ->
                Ligne(
                    "${DemandesFamille.libelleCible(d.cible)} : ${d.eleveNom}",
                    listOfNotNull(dateFr(d.creeLe), DemandesFamille.libelleStatut(d.statut), d.decisionMotif, DemandesFamille.resume(d.champs))
                        .filter { it.isNotBlank() }.joinToString(" · "),
                )
                if (DemandesFamille.retirable(d)) {
                    OutlinedButton(onClick = { aRetirer = d }, enabled = !envoi, modifier = Modifier.heightIn(min = 48.dp).testTag("changement-retirer-${d.id}")) { Text("Retirer") }
                }
                HorizontalDivider()
            }
        }
    }

    aRetirer?.let { d ->
        AlertDialog(
            properties = DIALOGUE_SECURISE,
            onDismissRequest = { aRetirer = null },
            title = { Text("Retirer cette demande ?") },
            text = { Text("${DemandesFamille.libelleCible(d.cible)} : ${d.eleveNom}") },
            confirmButton = {
                TextButton(onClick = {
                    aRetirer = null
                    agir("Demande retirée.") { modele.cles.executer("retrait-changement:${d.id}") { k -> client.retirerDemandeFamille(d.id, k) } }
                }) { Text("Retirer") }
            },
            dismissButton = { TextButton(onClick = { aRetirer = null }) { Text("Annuler") } },
        )
    }
}

@Composable
private fun FormulaireChangement(enfant: EnfantFamille, envoi: Boolean, envoyer: (fr.scolia.mobile.core.DemandeFamilleBody) -> Unit) {
    var cible by remember { mutableStateOf("adresse") }
    var s by remember { mutableStateOf(SaisieChangement()) }
    var tente by remember { mutableStateOf(false) }
    var confirmer by remember { mutableStateOf(false) }

    @Composable
    fun champ(libelle: String, valeur: String, tag: String, clavier: KeyboardType = KeyboardType.Text, lignes: Int = 1, surSaisie: (String) -> Unit) {
        OutlinedTextField(
            valeur, surSaisie,
            label = { Text(libelle) },
            singleLine = lignes == 1,
            minLines = lignes,
            keyboardOptions = KeyboardOptions(keyboardType = clavier),
            modifier = Modifier.fillMaxWidth().testTag(tag),
        )
    }

    Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Text("Que voulez-vous signaler pour ${enfant.prenom} ?", style = MaterialTheme.typography.titleSmall)
        Column(Modifier.selectableGroup()) {
            DemandesFamille.cibles(enfant.peutAutoriserSorties).forEach { c ->
                Row(
                    Modifier.fillMaxWidth().heightIn(min = 48.dp).selectable(selected = cible == c, role = Role.RadioButton, onClick = { cible = c; tente = false }).testTag("changement-cible-$c"),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    RadioButton(selected = cible == c, onClick = null)
                    Text(DemandesFamille.libelleCible(c), Modifier.padding(start = 8.dp))
                }
            }
        }
        when (cible) {
            "adresse" -> {
                champ("Ma nouvelle adresse", s.adresse, "changement-adresse", lignes = 3) { s = s.copy(adresse = it) }
                Text("Elle ne concerne que vous ; l'autre responsable ne la voit pas.", style = MaterialTheme.typography.bodySmall)
            }
            "contact_urgence", "remise" -> {
                champ("Prénom", s.prenom, "changement-prenom") { s = s.copy(prenom = it) }
                champ("Nom", s.nom, "changement-nom") { s = s.copy(nom = it) }
                champ("Téléphone", s.telephone, "changement-telephone", KeyboardType.Phone) { s = s.copy(telephone = it) }
                champ("Lien avec l'enfant (grand-mère, voisin…)", s.relation, "changement-relation") { s = s.copy(relation = it) }
            }
            "responsable", "situation" -> {
                champ("Qu'est-ce qui change ?", s.texte, "changement-texte", lignes = 3) { s = s.copy(texte = it) }
                Text(DemandesFamille.MENTION_SANTE, style = MaterialTheme.typography.bodySmall)
            }
            "assurance" -> {
                champ("Assureur", s.assureur, "changement-assureur") { s = s.copy(assureur = it) }
                champ("Numéro de contrat (facultatif)", s.contrat, "changement-contrat") { s = s.copy(contrat = it) }
                champ("Valable du (jj/mm/aaaa)", s.du, "changement-du") { s = s.copy(du = it) }
                champ("au (jj/mm/aaaa)", s.au, "changement-au") { s = s.copy(au = it) }
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Checkbox(s.civile, { s = s.copy(civile = it) })
                    Text("Responsabilité civile")
                }
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Checkbox(s.accident, { s = s.copy(accident = it) })
                    Text("Individuelle accident")
                }
            }
        }
        if (tente) DemandesFamille.erreur(cible, s)?.let { Text(it, color = MaterialTheme.colorScheme.error) }
        Button(
            onClick = { tente = true; if (DemandesFamille.erreur(cible, s) == null) confirmer = true },
            enabled = !envoi,
            modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("changement-envoyer"),
        ) { Text("Envoyer la demande") }
    }

    val corps = DemandesFamille.corps(enfant.id, cible, s)
    if (confirmer && corps != null) {
        AlertDialog(
            properties = DIALOGUE_SECURISE,
            onDismissRequest = { confirmer = false },
            title = { Text("Envoyer la demande ?") },
            text = { Text("${DemandesFamille.libelleCible(cible)} pour ${enfant.prenom}. ${DemandesFamille.MENTION_VERIFICATION}") },
            confirmButton = { TextButton(modifier = Modifier.testTag("changement-confirmer"), onClick = { confirmer = false; envoyer(corps) }) { Text("Envoyer") } },
            dismissButton = { TextButton(onClick = { confirmer = false }) { Text("Annuler") } },
        )
    }
}
