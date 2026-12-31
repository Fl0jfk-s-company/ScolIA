package fr.scolia.mobile.app.ecrans

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.Card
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
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import fr.scolia.mobile.app.AppModele
import fr.scolia.mobile.app.ui.Chargeur
import fr.scolia.mobile.app.ui.DIALOGUE_SECURISE
import fr.scolia.mobile.app.ui.MessageErreur
import fr.scolia.mobile.app.ui.MiseAJour
import fr.scolia.mobile.app.ui.Titre
import fr.scolia.mobile.core.AbsencePersonnel
import fr.scolia.mobile.core.AbsencesPersonnel
import fr.scolia.mobile.core.ChangerFinAbsenceBody
import fr.scolia.mobile.core.DeclarationAbsence
import fr.scolia.mobile.core.ErreurApi
import fr.scolia.mobile.core.Lecture
import kotlinx.coroutines.launch
import fr.scolia.mobile.core.annulerAbsence
import fr.scolia.mobile.core.confirmerAbsence
import fr.scolia.mobile.core.declarerAbsence
import fr.scolia.mobile.core.ecourterAbsence
import fr.scolia.mobile.core.mesAbsencesPersonnel
import fr.scolia.mobile.core.naturesAbsence
import fr.scolia.mobile.core.prolongerAbsence

/** Déclaration de l'écran « Mes absences » (une ligne dans [RegistreEcrans]). */
val ecranMesAbsences = EcranDeclare(fr.scolia.mobile.core.AbsencesPersonnel.MODULE_MES_ABSENCES) { m, _, _ -> EcranMesAbsences(m) }

/** GesteAbsence de l'agent sur l'une de ses absences, en attente de sa confirmation. */
private sealed interface GesteAbsence {
    val absence: AbsencePersonnel
    data class Annuler(override val absence: AbsencePersonnel) : GesteAbsence
    data class Prolonger(override val absence: AbsencePersonnel) : GesteAbsence
    data class Ecourter(override val absence: AbsencePersonnel) : GesteAbsence
    data class Confirmer(override val absence: AbsencePersonnel) : GesteAbsence
}

/**
 * Mes absences (absences du personnel, socle 15, lot A12) : tout agent déclare la sienne en trente secondes depuis son
 * téléphone, puis la suit (validée ? refusée ?), la prolonge, reprend plus tôt ou l'annule. Valider, requalifier, les
 * pièces justificatives, le remplacement et les compteurs restent sur le web (D-003). Le serveur décide de tout ; la
 * nature de l'absence n'est jamais devinée ici et le texte libre n'est proposé que si la nature le permet.
 */
@Composable
fun EcranMesAbsences(modele: AppModele) {
    val client = modele.client!!
    val portee = rememberCoroutineScope()
    var version by remember { mutableIntStateOf(0) }
    var debut by rememberSaveable { mutableStateOf("") }
    var fin by rememberSaveable { mutableStateOf("") }
    var heureDebut by rememberSaveable { mutableStateOf("") }
    var heureFin by rememberSaveable { mutableStateOf("") }
    var nature by remember { mutableStateOf<String?>(null) }
    var texte by remember { mutableStateOf("") }
    var provisoire by rememberSaveable { mutableStateOf(false) }
    var tente by remember { mutableStateOf(false) }
    var confirmer by remember { mutableStateOf(false) }
    var envoi by remember { mutableStateOf(false) }
    var erreur by remember { mutableStateOf<String?>(null) }
    var recu by remember { mutableStateOf<DeclarationAbsence?>(null) }
    var geste by remember { mutableStateOf<GesteAbsence?>(null) }
    var dateGeste by remember { mutableStateOf("") }
    var erreurGeste by remember { mutableStateOf<String?>(null) }

    /** Une écriture : gère session perdue, mise à jour requise, coupure ; renvoie vrai si elle a abouti. */
    fun ecrire(coupure: String, action: suspend () -> Unit, apres: () -> Unit = {}, surErreur: (String) -> Unit) {
        envoi = true
        portee.launch {
            try {
                action()
                apres()
                version++
            } catch (e: ErreurApi.NonAuthentifie) {
                modele.sessionPerdue()
            } catch (e: ErreurApi.AppliTropAncienne) {
                MiseAJour.exiger(e.message)
            } catch (e: kotlinx.coroutines.CancellationException) {
                throw e
            } catch (e: ErreurApi.HorsLigne) {
                surErreur(coupure)
            } catch (e: Exception) {
                surErreur(e.message ?: "Action impossible.")
            } finally {
                envoi = false
            }
        }
    }

    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Titre("Mes absences")
        SectionSollicitations(modele)
        Chargeur(version, modele::sessionPerdue, { Lecture(client.naturesAbsence(), false, System.currentTimeMillis()) }) { natures, _ ->
            val erreurSaisie = AbsencesPersonnel.erreur(AbsencesPersonnel.Saisie(debut, fin, heureDebut, heureFin, nature, texte, provisoire), natures)
            val permis = natures.firstOrNull { it.code == nature }?.texteLibrePermis == true
            Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                Text("Vous serez absent(e) ? Prévenez ici : la direction et les personnes qui organisent la journée sont informées. Votre motif n'est jamais montré à ceux qui organisent les cours.")
                recu?.let { r ->
                    Card(Modifier.fillMaxWidth().semantics { liveRegion = LiveRegionMode.Polite }.testTag("absence-recue")) {
                        Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(4.dp)) {
                            Text("Absence enregistrée", style = MaterialTheme.typography.titleMedium)
                            r.absences.forEach { a -> Text("${AbsencesPersonnel.periode(a)} · ${AbsencesPersonnel.libelleEtat(a.etat)}") }
                            if (r.chevauchements.isNotEmpty()) {
                                Text("Attention : cette période en recoupe une autre déjà déclarée. Vérifiez la liste ci-dessous ; rien n'a été bloqué.")
                            }
                        }
                    }
                }
                Text("Motif", style = MaterialTheme.typography.titleSmall)
                Row(
                    Modifier.fillMaxWidth().heightIn(min = 48.dp)
                        .selectable(selected = nature == null, role = Role.RadioButton, onClick = { nature = null }),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    RadioButton(selected = nature == null, onClick = null)
                    Text("Je préciserai plus tard", Modifier.padding(start = 8.dp))
                }
                natures.forEach { n ->
                    Row(
                        Modifier.fillMaxWidth().heightIn(min = 48.dp)
                            .selectable(selected = nature == n.code, role = Role.RadioButton, onClick = { nature = n.code }),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        RadioButton(selected = nature == n.code, onClick = null)
                        Text(n.libelle, Modifier.padding(start = 8.dp))
                    }
                }
                OutlinedTextField(
                    debut, { debut = it.take(10) }, label = { Text("Premier jour (JJ/MM/AAAA)") }, singleLine = true,
                    modifier = Modifier.fillMaxWidth().testTag("absence-debut"),
                )
                OutlinedTextField(
                    fin, { fin = it.take(10) }, label = { Text("Dernier jour (JJ/MM/AAAA)") }, singleLine = true,
                    modifier = Modifier.fillMaxWidth().testTag("absence-fin"),
                )
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    OutlinedTextField(
                        heureDebut, { heureDebut = it.take(5) }, label = { Text("De (08:30)") }, singleLine = true,
                        modifier = Modifier.weight(1f),
                    )
                    OutlinedTextField(
                        heureFin, { heureFin = it.take(5) }, label = { Text("À (12:00)") }, singleLine = true,
                        modifier = Modifier.weight(1f),
                    )
                }
                Text("Laissez les heures vides pour des journées entières.", style = MaterialTheme.typography.bodySmall)
                Row(
                    Modifier.fillMaxWidth().heightIn(min = 48.dp)
                        .toggleable(value = provisoire, role = Role.Checkbox, onValueChange = { provisoire = it }),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Checkbox(checked = provisoire, onCheckedChange = null)
                    Text("Je prolongerai peut-être : la fin est une estimation", Modifier.padding(start = 8.dp))
                }
                if (permis) {
                    OutlinedTextField(
                        texte, { texte = it.take(AbsencesPersonnel.TEXTE_MAX + 20) },
                        label = { Text("Précision (facultatif)") }, minLines = 2, modifier = Modifier.fillMaxWidth(),
                    )
                }
                if (tente && erreurSaisie != null) MessageErreur(erreurSaisie)
                MessageErreur(erreur)
                Button(
                    onClick = {
                        tente = true
                        if (erreurSaisie == null) confirmer = true
                    },
                    enabled = !envoi,
                    modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("absence-declarer"),
                ) { Text("Déclarer mon absence") }
            }

            if (confirmer) {
                val corps = AbsencesPersonnel.corps(AbsencesPersonnel.Saisie(debut, fin, heureDebut, heureFin, nature, texte, provisoire))
                AlertDialog(
                    properties = DIALOGUE_SECURISE,
                    onDismissRequest = { if (!envoi) confirmer = false },
                    title = { Text("Prévenir l'établissement ?") },
                    text = { Text("Votre absence du ${AbsencesPersonnel.net(debut)} au ${AbsencesPersonnel.net(fin)} sera enregistrée et la direction sera informée.") },
                    confirmButton = {
                        TextButton(
                            enabled = !envoi,
                            modifier = Modifier.testTag("absence-confirmer"),
                            onClick = {
                                erreur = null
                                recu = null
                                ecrire(
                                    AbsencesPersonnel.MESSAGE_COUPURE,
                                    { recu = modele.cles.executer(AbsencesPersonnel.intention(corps)) { k -> client.declarerAbsence(corps, k) } },
                                    {
                                        debut = ""; fin = ""; heureDebut = ""; heureFin = ""; nature = null; texte = ""; provisoire = false; tente = false
                                        confirmer = false
                                    },
                                    { m -> erreur = m; confirmer = false },
                                )
                            },
                        ) { Text("Envoyer") }
                    },
                    dismissButton = { TextButton(enabled = !envoi, onClick = { confirmer = false }) { Text("Annuler") } },
                )
            }
        }

        HorizontalDivider(Modifier.padding(vertical = 8.dp))
        Titre("Mon suivi")
        Chargeur(version, modele::sessionPerdue, { Lecture(client.mesAbsencesPersonnel(), false, System.currentTimeMillis()) }) { liste, _ ->
            val (avenir, passees) = liste.sortedByDescending { it.debut }.partition { AbsencesPersonnel.estAVenir(it) }
            if (liste.isEmpty()) Text("Aucune absence déclarée dans cet établissement.")
            if (avenir.isNotEmpty()) Text("En cours et à venir", style = MaterialTheme.typography.titleSmall)
            avenir.forEach { a -> CarteAbsence(a) { g -> geste = g; dateGeste = AbsencesPersonnel.dernierJourSaisie(a); erreurGeste = null } }
            if (passees.isNotEmpty()) Text("Passées ou annulées", style = MaterialTheme.typography.titleSmall)
            passees.forEach { a -> CarteAbsence(a) { } }
        }

        geste?.let { g ->
            val titre = when (g) {
                is GesteAbsence.Annuler -> "Annuler cette absence ?"
                is GesteAbsence.Prolonger -> "Prolonger l'absence"
                is GesteAbsence.Ecourter -> "Reprendre plus tôt"
                is GesteAbsence.Confirmer -> "Confirmer cette absence ?"
            }
            AlertDialog(
                properties = DIALOGUE_SECURISE,
                onDismissRequest = { if (!envoi) geste = null },
                title = { Text(titre) },
                text = {
                    Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                        Text(AbsencesPersonnel.periode(g.absence))
                        when (g) {
                            is GesteAbsence.Annuler -> Text("Rien n'est supprimé : l'absence est marquée annulée et la direction en est informée. Possible seulement avant son début.")
                            is GesteAbsence.Confirmer -> Text("Un collègue l'a signalée pour vous. Confirmez que vous êtes bien absent(e) ; vous précisez le motif ensuite avec la direction.")
                            is GesteAbsence.Prolonger, is GesteAbsence.Ecourter -> OutlinedTextField(
                                dateGeste, { dateGeste = it.take(10) },
                                label = { Text(if (g is GesteAbsence.Prolonger) "Nouveau dernier jour (JJ/MM/AAAA)" else "Dernier jour d'absence (JJ/MM/AAAA)") },
                                singleLine = true, modifier = Modifier.fillMaxWidth().testTag("absence-geste-date"),
                            )
                        }
                        if (g is GesteAbsence.Ecourter) Text(AbsencesPersonnel.AVIS_REPRISE, style = MaterialTheme.typography.bodySmall)
                        MessageErreur(erreurGeste)
                    }
                },
                confirmButton = {
                    TextButton(
                        enabled = !envoi,
                        modifier = Modifier.testTag("absence-geste-ok"),
                        onClick = {
                            val id = g.absence.id
                            val corpsFin: ChangerFinAbsenceBody? = AbsencesPersonnel.corpsFin(dateGeste)
                            if ((g is GesteAbsence.Prolonger || g is GesteAbsence.Ecourter) && corpsFin == null) {
                                erreurGeste = "Écrivez le jour comme 05/12/2026."
                                return@TextButton
                            }
                            erreurGeste = null
                            ecrire(
                                AbsencesPersonnel.MESSAGE_COUPURE,
                                {
                                    when (g) {
                                        is GesteAbsence.Annuler -> modele.cles.executer("annuler:$id") { k -> client.annulerAbsence(id, k) }
                                        is GesteAbsence.Confirmer -> modele.cles.executer("confirmer:$id") { k -> client.confirmerAbsence(id, cle = k) }
                                        is GesteAbsence.Prolonger -> modele.cles.executer(AbsencesPersonnel.intentionChangerFin("prolonger", id, corpsFin!!)) { k -> client.prolongerAbsence(id, corpsFin, k) }
                                        is GesteAbsence.Ecourter -> modele.cles.executer(AbsencesPersonnel.intentionChangerFin("ecourter", id, corpsFin!!)) { k -> client.ecourterAbsence(id, corpsFin, k) }
                                    }
                                },
                                { geste = null },
                                { m -> erreurGeste = m },
                            )
                        },
                    ) { Text("Valider") }
                },
                dismissButton = { TextButton(enabled = !envoi, onClick = { geste = null }) { Text("Fermer") } },
            )
        }
    }
}

@Composable
private fun CarteAbsence(a: AbsencePersonnel, surGeste: (GesteAbsence) -> Unit) {
    Card(Modifier.fillMaxWidth().testTag("absence-${a.id}")) {
        Column(Modifier.padding(12.dp).semantics(mergeDescendants = true) { }, verticalArrangement = Arrangement.spacedBy(4.dp)) {
            Text(AbsencesPersonnel.titre(a), style = MaterialTheme.typography.titleMedium)
            Text(AbsencesPersonnel.periode(a))
            Text(AbsencesPersonnel.libelleEtat(a.etat), style = MaterialTheme.typography.bodySmall)
            if (a.decision == "externe") Text("Décision de l'employeur ; l'établissement la prend en compte.", style = MaterialTheme.typography.bodySmall)
        }
        Row(Modifier.padding(horizontal = 8.dp), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            if (AbsencesPersonnel.peutConfirmer(a)) OutlinedButton({ surGeste(GesteAbsence.Confirmer(a)) }, Modifier.heightIn(min = 48.dp)) { Text("Confirmer") }
            if (AbsencesPersonnel.peutChangerFin(a)) {
                OutlinedButton({ surGeste(GesteAbsence.Prolonger(a)) }, Modifier.heightIn(min = 48.dp)) { Text("Prolonger") }
                OutlinedButton({ surGeste(GesteAbsence.Ecourter(a)) }, Modifier.heightIn(min = 48.dp)) { Text("Reprendre plus tôt") }
            }
            if (AbsencesPersonnel.peutAnnuler(a)) OutlinedButton({ surGeste(GesteAbsence.Annuler(a)) }, Modifier.heightIn(min = 48.dp)) { Text("Annuler") }
        }
    }
}
