// The stored entries a client counts as mail accounts (ReservedConfigs.swift): the Allodia grant
// and the own endpoint's key are the core's own, so neither makes a first run into a later one,
// and a debug launch carries both over. Which entry is which is asked of the core, so these run
// against the real bindings.

import MailcalBindings
import Testing

@testable import MailcalUI

private let endpointKey = "[ai_endpoint]\nkey = \"sk-test\"\n"
private let allodiaGrant = """
    [allodia]
    email = "person@test.local"
    refresh_token = "refresh"
    """
private let mailAccount = config("person")

@Suite struct ReservedConfigsTests {
    @Test func aSavedEndpointKeyIsNotAMailAccount() {
        #expect(holdsNoMailAccount([endpointKey]))
        #expect(holdsNoMailAccount([endpointKey, allodiaGrant]))
    }

    @Test func aMailAccountBesideThemIsCounted() {
        #expect(!holdsNoMailAccount([endpointKey, allodiaGrant, mailAccount]))
        #expect(holdsNoMailAccount([]))
    }

    /// The store fails the launch when the entry it could not read may be a mail account.
    @Test func anEntryThatCouldNotBeReadIsNotCounted() {
        #expect(holdsNoMailAccount([""]))
        #expect(!holdsNoMailAccount(["", mailAccount]))
    }

    /// The core would leave it out and open an empty mailbox.
    @Test func aConfigTheCoreCannotReadIsNotCounted() {
        #expect(holdsNoMailAccount(["not a config"]))
        #expect(holdsNoMailAccount(["not a config", endpointKey]))
        #expect(!holdsNoMailAccount(["not a config", mailAccount]))
    }

    @Test func aDebugLaunchCarriesTheKeyAndTheGrantOverAndNothingElse() {
        #expect(
            reservedConfigs([mailAccount, endpointKey, allodiaGrant])
                == [endpointKey, allodiaGrant])
    }
}
