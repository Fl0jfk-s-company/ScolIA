package fr.scolia.mobile.app.ui

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.unit.dp
import fr.scolia.mobile.app.AppModele
import fr.scolia.mobile.app.InvitationEnCours
import fr.scolia.mobile.core.ParcoursInvitation

/**
 * Acceptation d'une invitation d'agent (MB3c). Ouvrir le lien n'agit jamais : l'aperçu n'a aucun effet, l'acceptation part
 * d'un bouton. Les mots de passe restent en mémoire (`remember`, pas `rememberSaveable`) et sont effacés à l'envoi.
 */
@Composable
fun EcranInvitation(modele: AppModele, inv: InvitationEnCours) {
    var mdp by remember { mutableStateOf("") }
    var confirmation by remember { mutableStateOf("") }
    var email by remember { mutableStateOf("") }
    var nom by remember { mutableStateOf("") }
    var refus by remember { mutableStateOf<String?>(null) }
    Column(
        Modifier.fillMaxSize().safeDrawingPadding().verticalScroll(rememberScrollState()).padding(24.dp),
        verticalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        Titre("Rejoindre votre établissement")
        val apercu = inv.apercu
        val fin = inv.acceptee
        when {
            fin != null -> {
                Text("Invitation acceptée.")
                if (fin.passkeyAEnroler) {
                    Text("À votre première connexion, vous enregistrerez une passkey : elle est nécessaire pour accéder à votre espace.")
                }
                if (fin.avantArrivee) Text("Votre accès sera complet à votre date d'arrivée.")
                Button(
                    onClick = { modele.fermerInvitation() },
                    modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp),
                ) { Text(if (modele.etat is fr.scolia.mobile.core.EtatConnexion.Connecte) "Continuer" else "Me connecter") }
            }
            apercu == null -> {
                if (modele.occupe) {
                    Text("Vérification de l'invitation…")
                } else {
                    Text("Cette invitation est invalide, expirée ou déjà utilisée. Demandez à votre établissement de vous en envoyer une nouvelle.")
                    TextButton(onClick = { modele.fermerInvitation() }, modifier = Modifier.heightIn(min = 48.dp)) { Text("Fermer") }
                }
            }
            else -> {
                Text("Vous êtes invité(e) à rejoindre votre établissement avec le profil « ${apercu.profil} ».")
                if (apercu.avantArrivee) {
                    Text("Votre engagement commence plus tard : l'accès sera réduit jusqu'à votre date d'arrivée.")
                }
                when (val p = ParcoursInvitation.parcours(apercu)) {
                    is ParcoursInvitation.Parcours.Rattacher -> {
                        Text("Vous êtes connecté avec votre compte. Confirmez le rattachement de ce compte à cet établissement.")
                        Button(
                            onClick = { modele.accepterInvitation(ParcoursInvitation.rattachement(inv.jeton)) },
                            enabled = !modele.occupe,
                            modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp),
                        ) { Text("Confirmer le rattachement") }
                    }
                    is ParcoursInvitation.Parcours.Creer -> {
                        if (p.parQr) {
                            OutlinedTextField(
                                nom, { nom = it }, label = { Text("Votre nom") }, singleLine = true,
                                modifier = Modifier.fillMaxWidth(),
                            )
                            OutlinedTextField(
                                email, { email = it }, label = { Text("Adresse e-mail") }, singleLine = true,
                                keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Email),
                                modifier = Modifier.fillMaxWidth(),
                            )
                        }
                        OutlinedTextField(
                            mdp, { mdp = it }, label = { Text("Mot de passe") },
                            supportingText = { Text("12 caractères au moins.") },
                            singleLine = true,
                            visualTransformation = PasswordVisualTransformation(),
                            keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Password),
                            modifier = Modifier.fillMaxWidth(),
                        )
                        OutlinedTextField(
                            confirmation, { confirmation = it }, label = { Text("Confirmer le mot de passe") },
                            singleLine = true,
                            visualTransformation = PasswordVisualTransformation(),
                            keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Password),
                            modifier = Modifier.fillMaxWidth(),
                        )
                        Button(
                            onClick = {
                                when (val s = ParcoursInvitation.saisieCreation(inv.jeton, p.parQr, mdp, confirmation, email, nom)) {
                                    is ParcoursInvitation.Saisie.Refus -> refus = s.message
                                    is ParcoursInvitation.Saisie.Ok -> {
                                        refus = null
                                        modele.accepterInvitation(s.acceptation)
                                        mdp = ""
                                        confirmation = ""
                                    }
                                }
                            },
                            enabled = !modele.occupe,
                            modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp),
                        ) { Text("Accepter l'invitation") }
                    }
                }
                TextButton(onClick = { modele.fermerInvitation() }, modifier = Modifier.heightIn(min = 48.dp)) { Text("Plus tard") }
            }
        }
        MessageErreur(refus ?: modele.erreur)
    }
}
