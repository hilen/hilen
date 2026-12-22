# Each case contains its name, the function that must fail and a sed expression.
cases_file := tests/verification/$(SUITE).cases
cases := $(shell cut -d ' ' -f 1 $(cases_file))
platforms := ILP32 Linux64 LLP64
source := $(PROOF_DIR)/$(SUITE).c

ifeq ($(strip $(cases)),)
$(error No cases found in $(cases_file))
endif
ifneq ($(words $(cases)),$(words $(sort $(cases))))
$(error Duplicate case in $(cases_file))
endif

.PHONY: all $(platforms) $(cases)
all: $(platforms) $(cases)

$(platforms):
	@log="$(PROOF_DIR)/$(SUITE)-$@.log"; \
	if "$(VERIFAST)" -c -target $@ "$(source)" > "$$log" 2>&1; then \
		printf '%s: %s\n' '$(SUITE)/$@' "$$(tail -n 1 "$$log")"; \
	else cat "$$log" >&2; exit 1; fi

$(cases):
	@set -eu; \
	row=$$(grep '^$@ ' "$(cases_file)"); \
	spec=$${row#* }; function_name=$${spec%% *}; edit=$${spec#* }; \
	file="$(PROOF_DIR)/$@.c"; log="$(PROOF_DIR)/$@.log"; \
	sed "$$edit" "$(source)" > "$$file"; \
	if cmp -s "$(source)" "$$file"; then echo "No change for $@" >&2; exit 1; fi; \
	line=$$(sed -n "/^[a-zA-Z][^=(]*[ *]$$function_name(/=" "$$file"); \
	case "$$line" in ''|*[!0-9]*) echo "Expected one definition of $$function_name in $$file" >&2; exit 1;; esac; \
	if "$(VERIFAST)" -c -target Linux64 -focus "$$file:$$line" "$$file" > "$$log" 2>&1; then \
		echo "Unexpected proof success for $@" >&2; exit 1; \
	fi; \
	grep -Fq 'error:' "$$log" && grep -F "Verifying function '$$function_name'" "$$log" || { cat "$$log" >&2; exit 1; }
