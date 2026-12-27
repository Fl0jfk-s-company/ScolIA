package fr.scolia.mobile.app.ecrans

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.Checkbox
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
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
import fr.scolia.mobile.core.EnfantFamille
import fr.scolia.mobile.core.ErreurApi
import fr.scolia.mobile.core.Lecture
import fr.scolia.mobile.core.Procuration
import fr.scolia.mobile.core.ProcurationDemande
import fr.scolia.mobile.core.Procurations
import fr.scolia.mobile.core.SaisieProcuration
import fr.scolia.mobile.core.demanderProcuration
import fr.scolia.mobile.core.mesProcurations
import fr.scolia.mobile.core.revoquerProcuration
import kotlinx.coroutines.launch
import java.time.LocalDate

/** Déclaration de l'écran « Procurations » (une ligne dans [RegistreEcrans]). */
val ecranProcurations = EcranDeclare(Procurations.MODULE) { m, _, _ -> EcranProcurations(m) }

/**
 * Famille : procurations temporaires (socle 4, A5). Demander, suivre, retirer (effet immédiat). Lecture directe, rien sur
 * l'appareil ; demande et retrait confirmés.
 */
@Composable
fun EcranProcurations(modele: AppModele) {
    val client = modele.client!!
    var version by remember { mutableIntStateOf(0) }
    // Le formulaire n'est vidé qu'après un succès : après une coupure, la saisie reste pour un nouvel essai (même clé).
    var envois by remember { mutableIntStateOf(0) }
    var info by remember { mutableStateOf<String?>(null) }
    var erreur by remember { mutableStateOf<String?>(null) }
    var envoi by remember { mutableStateOf(false) }
    var aRevoquer by remember { mutableStateOf<Procuration?>(null) }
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
                erreur = "Pas de réseau : l'action n'est peut-être pas passée. Vérifiez « Mes procurations » avant de recommencer."
                version++
            } catch (x: Exception) {
                erreur = x.message
            } finally {
                envoi = false
            }
        }
    }

    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Titre("Procurations temporaires")
        Text("Confier pour trois mois au plus les actes du quotidien. Le secrétariat vérifie avant que cela vaille.", style = MaterialTheme.typography.bodyMedium)
        info?.let { Text(it, Modifier.testTag("procuration-info")) }
        MessageErreur(erreur)
        AvecEnfants(modele) { enfant ->
            key(enfant.id, envois) {
                FormulaireProcuration(enfant, envoi) { corps ->
                    agir("Demande envoyée au secrétariat.") {
                        modele.cles.executer(Procurations.intention(corps)) { k -> client.demanderProcuration(corps, k) }
                    }
                }
            }
        }
        Titre("Mes procurations")
        Chargeur("procurations-$version", modele::sessionPerdue, {
            Lecture(client.mesProcurations(), false, System.currentTimeMillis())
        }) { liste, _ ->
            if (liste.isEmpty()) Text("Aucune procuration.")
            liste.forEach { p ->
                Ligne(
                    "${p.prenom} ${p.nom} : ${p.eleveNom}",
                    listOfNotNull(
                        Procurations.libelleStatut(p.statut), p.refusMotif, "du ${dateFr(p.du)} au ${dateFr(p.au)}",
                        p.droits.joinToString(", ") { Procurations.libelleDroit(it) }.ifBlank { null },
                    ).joinToString(" · "),
                )
                if (Procurations.revocable(p)) {
                    OutlinedButton(onClick = { aRevoquer = p }, enabled = !envoi, modifier = Modifier.heightIn(min = 48.dp).testTag("procuration-retirer-${p.id}")) { Text("Retirer") }
                }
                HorizontalDivider()
            }
        }
    }

    aRevoquer?.let { p ->
        AlertDialog(
            properties = DIALOGUE_SECURISE,
            onDismissRequest = { aRevoquer = null },
            title = { Text("Retirer la procuration de ${p.prenom} ${p.nom} ?") },
            text = { Text("L'effet est immédiat pour ${p.eleveNom}.") },
            confirmButton = {
                TextButton(onClick = {
                    aRevoquer = null
                    agir("Procuration retirée.") { modele.cles.executer("retrait-procuration:${p.id}") { k -> client.revoquerProcuration(p.id, k) } }
                }) { Text("Retirer") }
            },
            dismissButton = { TextButton(onClick = { aRevoquer = null }) { Text("Annuler") } },
        )
    }
}

@Composable
private fun FormulaireProcuration(enfant: EnfantFamille, envoi: Boolean, envoyer: (ProcurationDemande) -> Unit) {
    var s by remember { mutableStateOf(SaisieProcuration(droits = if (enfant.peutAutoriserSorties) setOf("remise") else emptySet())) }
    var tente by remember { mutableStateOf(false) }
    var confirmer by remember { mutableStateOf(false) }

    @Composable
    fun champ(libelle: String, valeur: String, tag: String, clavier: KeyboardType = KeyboardType.Text, surSaisie: (String) -> Unit) {
        OutlinedTextField(
            valeur, surSaisie, label = { Text(libelle) }, singleLine = true,
            keyboardOptions = KeyboardOptions(keyboardType = clavier),
            modifier = Modifier.fillMaxWidth().testTag(tag),
        )
    }

    Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Text("Nouvelle demande pour ${enfant.prenom}", style = MaterialTheme.typography.titleSmall)
        champ("Prénom de la personne", s.prenom, "procuration-prenom") { s = s.copy(prenom = it) }
        champ("Nom de la personne", s.nom, "procuration-nom") { s = s.copy(nom = it) }
        champ("Téléphone (facultatif)", s.telephone, "procuration-telephone", KeyboardType.Phone) { s = s.copy(telephone = it) }
        champ("Lien avec l'enfant", s.relation, "procuration-relation") { s = s.copy(relation = it) }
        champ("Du (jj/mm/aaaa)", s.du, "procuration-du") { s = s.copy(du = it) }
        champ("Au (jj/mm/aaaa, trois mois au plus)", s.au, "procuration-au") { s = s.copy(au = it) }
        Text("Ce que la personne pourra faire", style = MaterialTheme.typography.titleSmall)
        Procurations.droitsProposables(enfant.peutAutoriserSorties).forEach { d ->
            Row(verticalAlignment = Alignment.CenterVertically) {
                Checkbox(d in s.droits, { coche -> s = s.copy(droits = if (coche) s.droits + d else s.droits - d) }, modifier = Modifier.testTag("procuration-droit-$d"))
                Text(Procurations.libelleDroit(d))
            }
        }
        if (tente) Procurations.erreur(s, LocalDate.now())?.let { Text(it, color = MaterialTheme.colorScheme.error) }
        Button(
            onClick = { tente = true; if (Procurations.erreur(s, LocalDate.now()) == null) confirmer = true },
            enabled = !envoi,
            modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("procuration-envoyer"),
        ) { Text("Envoyer la demande") }
    }

    val corps = Procurations.corps(enfant.id, s, LocalDate.now())
    if (confirmer && corps != null) {
        AlertDialog(
            properties = DIALOGUE_SECURISE,
            onDismissRequest = { confirmer = false },
            title = { Text("Demander cette procuration ?") },
            text = { Text("${corps.prenom} ${corps.nom} pour ${enfant.prenom}, du ${dateFr(corps.du)} au ${dateFr(corps.au)} : " + corps.droits.joinToString(", ") { Procurations.libelleDroit(it) } + ".") },
            confirmButton = { TextButton(modifier = Modifier.testTag("procuration-confirmer"), onClick = { confirmer = false; envoyer(corps) }) { Text("Envoyer") } },
            dismissButton = { TextButton(onClick = { confirmer = false }) { Text("Annuler") } },
        )
    }
}
